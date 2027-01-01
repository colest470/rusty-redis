use tokio::io::{AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};
use tokio::sync::{broadcast, oneshot};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::env;
use std::path::PathBuf;

mod helper;

mod inbuilt {
    pub mod exec;
    pub mod increment;
    pub mod multi;
    pub mod set_get;
    pub mod type_checker;
    pub mod xadd;
    pub mod xrange;
    pub mod xread;
    pub mod zscore;
    pub mod lrange;
    pub mod rpush;
    pub mod lpush;
    pub mod llen;
    pub mod lpop;
    pub mod blpop;
    pub mod watch;
    pub mod info;
    pub mod config;
    pub mod rdb;
    pub mod keys;
    pub mod sub;
    pub mod zadd;
    pub mod zcard;
    pub mod zrank;
    pub mod zrange;
    pub mod zrem;
    pub mod setbit;
    pub mod geo;
    pub mod acl;
}

mod replica {
    pub mod repl;
    pub mod wait;
}

use inbuilt::{
    increment::increment,
    multi::multi,
    set_get::set_get,
    type_checker::type_checker,
    xadd::xadd,
    lrange::lrange,
};
use inbuilt::watch::{mark_modified, mark_set_modified, KeyVersions};

use crate::inbuilt::config;

pub struct ConnectionState {
    pub subscriptions: HashSet<String>,
    subscriber_counts: Arc<Mutex<HashMap<String, usize>>>,
}

impl ConnectionState {
    pub fn new(subscriber_counts: Arc<Mutex<HashMap<String, usize>>>) -> Self {
        ConnectionState {
            subscriptions: HashSet::new(),
            subscriber_counts,
        }
    }

    pub fn subscribe(&mut self, channel: String) -> usize {
        if self.subscriptions.insert(channel.clone()) {
            let mut counts = self.subscriber_counts.lock().unwrap();
            *counts.entry(channel).or_insert(0) += 1;
        }
        self.subscriptions.len()
    }

    pub fn unsubscribe(&mut self, channel: &str) -> usize {
        if self.subscriptions.remove(channel) {
            Self::decrement_count(&self.subscriber_counts, channel);
        }
        self.subscriptions.len()
    }

    pub fn clear_subscriptions(&mut self) {
        let subscriptions = std::mem::take(&mut self.subscriptions);
        let mut counts = self.subscriber_counts.lock().unwrap();
        for channel in subscriptions {
            if let Some(count) = counts.get_mut(&channel) {
                *count -= 1;
                if *count == 0 {
                    counts.remove(&channel);
                }
            }
        }
    }

    fn decrement_count(
        subscriber_counts: &Arc<Mutex<HashMap<String, usize>>>,
        channel: &str,
    ) {
        let mut counts = subscriber_counts.lock().unwrap();
        if let Some(count) = counts.get_mut(channel) {
            *count -= 1;
            if *count == 0 {
                counts.remove(channel);
            }
        }
    }
}

impl Drop for ConnectionState {
    fn drop(&mut self) {
        self.clear_subscriptions();
    }
}

fn geo_write_destination(args: &[String]) -> Option<&str> {
    let command = args.first()?.to_ascii_uppercase();
    match command.as_str() {
        "GEOADD" | "GEOSEARCHSTORE" => args.get(1).map(String::as_str),
        "GEORADIUS" | "GEORADIUSBYMEMBER" => args
            .iter()
            .position(|arg| arg.eq_ignore_ascii_case("STORE") || arg.eq_ignore_ascii_case("STOREDIST"))
            .and_then(|index| args.get(index + 1))
            .map(String::as_str),
        _ => None,
    }
}

#[tokio::main]
async fn main() {
    let args: Vec<_> = env::args().collect();

    let replica_of = args
        .windows(2)
        .find(|pair| pair[0] == "--replicaof")
        .and_then(|pair| {
            let mut values = pair[1].split_whitespace();
            let host = values.next()?;
            let port = values.next()?.parse::<u16>().ok()?;
            Some((host.to_string(), port))
        });
    let is_replica: bool = replica_of.is_some();

    let port = args
        .windows(2)
        .find(|pair| pair[0] == "--port")
        .and_then(|pair| pair[1].parse::<u16>().ok())
        .unwrap_or(6379);

    let rdb_dir = args
        .windows(2)
        .find(|pair| pair[0] == "--dir")
        .map(|pair| pair[1].clone())
        .unwrap_or_else(|| String::from("/app"));
    let rdb_dbfilename = args
        .windows(2)
        .find(|pair| pair[0] == "--dbfilename")
        .map(|pair| pair[1].clone())
        .unwrap_or_else(|| String::from("dump.rdb"));

    // $ ./your_program.sh --dir /tmp/aof-5146 --appendonly yes --appenddirname apple --appendfilename blueberry.aof --appendfsync always
    let (appendonly_bool, appenddirname, appendfilename, appendfsync) = helper::append_args(&args);

    config::config_set(rdb_dir.clone(), rdb_dbfilename.clone(), appendonly_bool.clone(), appenddirname.clone(), appendfilename.clone(), appendfsync.clone());

    let address = format!("127.0.0.1:{}", port);
    let listener = TcpListener::bind(address).await.unwrap();

    let _master_stream = if let Some((master_host, master_port)) = replica_of {
        let stream = TcpStream::connect((master_host.as_str(), master_port))
            .await
            .unwrap_or_else(|error| panic!("Failed to connect to master: {error}"));
        let mut stream = BufReader::new(stream);

        helper::send_replica_handshake_command(&mut stream, b"*1\r\n$4\r\nPING\r\n", "PING")
            .await;

        let listening_port_command = format!(
            "*3\r\n$8\r\nREPLCONF\r\n$14\r\nlistening-port\r\n${}\r\n{}\r\n",
            port.to_string().len(),
            port
        );

        helper::send_replica_handshake_command(
            &mut stream,
            listening_port_command.as_bytes(),
            "REPLCONF listening-port",
        )
        .await;

        helper::send_replica_handshake_command(
            &mut stream,
            b"*3\r\n$8\r\nREPLCONF\r\n$4\r\ncapa\r\n$6\r\npsync2\r\n",
            "REPLCONF capa",
        )
        .await;

        helper::send_replica_handshake_command(
            &mut stream,
            b"*3\r\n$5\r\nPSYNC\r\n$1\r\n?\r\n$2\r\n-1\r\n",
            "PSYNC",
        )
        .await;

        helper::read_replica_snapshot(&mut stream).await;

        Some(stream)
    } else {
        None
    };

    let set_hash: Arc<Mutex<HashMap<String, String>>> = Arc::new(Mutex::new(HashMap::new()));
    let xadd_ids: Arc<Mutex<HashMap<String, Vec<String>>>> = Arc::new(Mutex::new(HashMap::new()));
    let rpush_list: Arc<Mutex<HashMap<String, Vec<String>>>> = Arc::new(Mutex::new(HashMap::new()));
    let blpop: Arc<Mutex<HashMap<String, VecDeque<oneshot::Sender<String>>>>> = Arc::new(Mutex::new(HashMap::new()));
    let key_versions: KeyVersions = Arc::new(Mutex::new(HashMap::new()));
    let subscriber_counts: Arc<Mutex<HashMap<String, usize>>> = Arc::new(Mutex::new(HashMap::new()));
    let zadd_list: Arc<Mutex<HashMap<String, Vec<Vec<String>>>>> = Arc::new(Mutex::new(HashMap::new()));
    let user_password: Arc<Mutex<HashMap<String, String>>> = Arc::new(Mutex::new(HashMap::new()));

    let rdb_path = std::path::Path::new(&rdb_dir).join(&rdb_dbfilename);
    match inbuilt::rdb::load_strings(&rdb_path) {
        Ok(snapshot) => set_hash.lock().unwrap().extend(snapshot),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => eprintln!("Failed to load RDB file {}: {error}", rdb_path.display()),
    }

    if appendonly_bool {
        let directory_path = PathBuf::from(&rdb_dir).join(&appenddirname);
        let manifest_path = directory_path.join(format!("{appendfilename}.manifest"));

        match std::fs::read_to_string(&manifest_path) {
            Ok(manifest) => {
                let incremental_filename = manifest.lines().find_map(|line| {
                    let fields: Vec<_> = line.split_whitespace().collect();
                    if fields.first() == Some(&"file")
                        && fields.get(4) == Some(&"type")
                        && fields.get(5) == Some(&"i")
                    {
                        fields.get(1).copied()
                    } else {
                        None
                    }
                });

                if let Some(filename) = incremental_filename {
                    let aof_path = directory_path.join(filename);
                    match std::fs::read(&aof_path) {
                        Ok(contents) => match helper::parse_resp_commands(&contents) {
                            Some(commands) => {
                                for command in commands {
                                    if command.first().is_some_and(|name| name.eq_ignore_ascii_case("SET")) {
                                        let _ = set_get(command, &set_hash);
                                    } else if command.first().is_some_and(|name| name.eq_ignore_ascii_case("SETBIT")) {
                                        let _ = inbuilt::setbit::setbit(&command, &set_hash);
                                    } else if command.first().is_some_and(|name| name.eq_ignore_ascii_case("BITOP")) {
                                        let _ = inbuilt::setbit::bitop(&command, &set_hash);
                                    } else if command.first().is_some_and(|name| {
                                        matches!(name.to_ascii_uppercase().as_str(), "GEOADD" | "GEOSEARCHSTORE" | "GEORADIUS" | "GEORADIUSBYMEMBER")
                                    }) {
                                        let _ = inbuilt::geo::execute(&command, &zadd_list);
                                    }
                                }
                            }
                            None => eprintln!("Failed to parse AOF file {}", aof_path.display()),
                        },
                        Err(error) => eprintln!("Failed to read AOF file {}: {error}", aof_path.display()),
                    }
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => eprintln!("Failed to read AOF manifest {}: {error}", manifest_path.display()),
        }
    }

    let (replication_tx, _) = broadcast::channel::<Vec<u8>>(1024);
    let (pubsub_tx, _) = broadcast::channel::<(String, String)>(1024);
    let replication_state = replica::wait::new_replication_state();
    let replication_offset = Arc::new(AtomicUsize::new(0));

    if let Some(mut master_stream) = _master_stream {
        let set_hash = Arc::clone(&set_hash);
        let rpush_list = Arc::clone(&rpush_list);
        let zadd_list = Arc::clone(&zadd_list);
        let key_versions = Arc::clone(&key_versions);

        tokio::spawn(async move {
            replica::repl::replicate(&mut master_stream, &set_hash, &rpush_list, &zadd_list, &key_versions).await;
        });
    }

    loop {
        let (stream, peer) = listener.accept().await.unwrap();
        let (mut read_stream, mut stream) = tokio::io::split(stream);
        let mut replication_rx = replication_tx.subscribe();
        let mut pubsub_rx = pubsub_tx.subscribe();
        let replication_tx = replication_tx.clone();
        let pubsub_tx = pubsub_tx.clone();
        let replication_state = Arc::clone(&replication_state);
        let replication_offset = Arc::clone(&replication_offset);

        let set_hash = Arc::clone(&set_hash);
        let xadd_ids = Arc::clone(&xadd_ids);
        let rpush_list = Arc::clone(&rpush_list);
        let blpop = Arc::clone(&blpop);
        let zadd_list = Arc::clone(&zadd_list);
        let key_versions = Arc::clone(&key_versions);
        let subscriber_counts = Arc::clone(&subscriber_counts);
        let rdb_dir = rdb_dir.clone();
        let rdb_dbfilename = rdb_dbfilename.clone();
        let appendfsync = appendfsync.clone();
        let appendonly_bool = appendonly_bool;
        let appendfilename = appendfilename.clone();
        let appenddirname = appenddirname.clone();
        let user_password = Arc::clone(&user_password);

        tokio::spawn(async move {
            let mut connection_state = ConnectionState::new(Arc::clone(&subscriber_counts));
            let mut is_multi = false;
            let mut is_replica_connection = false;
            let mut replica_registration = None;
            let mut qued_commands: Vec<String> = Vec::new();
            let mut watched_keys: HashMap<String, u64> = HashMap::new();

            let mut buf = [0u8; 1024];

            loop {
                let read_result = tokio::select! {
                    result = read_stream.read(&mut buf) => result,
                    replication = replication_rx.recv() => {
                        match replication {
                            Ok(command) if is_replica_connection => {
                                if stream.write_all(&command).await.is_err() {
                                    return;
                                }
                            }
                            Ok(_) => {}
                            Err(broadcast::error::RecvError::Lagged(_)) if is_replica_connection => {
                                eprintln!("Replica connection fell behind the replication stream");
                                return;
                            }
                            Err(broadcast::error::RecvError::Lagged(_)) => {}
                            Err(broadcast::error::RecvError::Closed) => return,
                        }
                        continue;
                    }
                    published = pubsub_rx.recv() => {
                        match published {
                            Ok((channel, message))
                                if connection_state.subscriptions.contains(&channel) =>
                            {
                                let response = format!(
                                    "*3\r\n$7\r\nmessage\r\n${}\r\n{}\r\n${}\r\n{}\r\n",
                                    channel.len(), channel, message.len(), message
                                );
                                if stream.write_all(response.as_bytes()).await.is_err() {
                                    return;
                                }
                            }
                            Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                            Err(broadcast::error::RecvError::Closed) => return,
                        }
                        continue;
                    }
                };

                match read_result {
                    Ok(0) => return,
                    Ok(n) => {
                        let input_arg = match helper::parse_command(&buf[..n]) {
                            Some(v) => v,
                            None => continue,
                        };

                        let command = input_arg
                            .first()
                            .map(String::as_str)
                            .unwrap_or("");

                        if !connection_state.subscriptions.is_empty()
                            && !["SUBSCRIBE", "UNSUBSCRIBE", "PSUBSCRIBE", "PUNSUBSCRIBE", "PING", "QUIT", "RESET"]
                                .iter()
                                .any(|allowed| command.eq_ignore_ascii_case(allowed))
                        {
                            let response = format!(
                                "-ERR Can't execute '{}' in subscribed mode\r\n",
                                command.to_ascii_lowercase()
                            );
                            if stream.write_all(response.as_bytes()).await.is_err() {
                                return;
                            }
                            continue;
                        }

                        if !is_replica_connection
                            && (matches!(command, "SET" | "SETBIT" | "BITOP" | "DEL" | "INCR" | "DECR" | "EXPIRE" | "LPUSH" | "RPUSH")
                                || geo_write_destination(&input_arg).is_some())
                        {
                            let encoded = helper::encode_resp_command(&input_arg);
                            replication_offset.fetch_add(encoded.len(), Ordering::SeqCst);
                            let _ = replication_tx.send(encoded.into_bytes());
                        }

                        if appendonly_bool
                            && appendfsync == "always"
                            && (matches!(command, "SET" | "SETBIT" | "BITOP")
                                || geo_write_destination(&input_arg).is_some())
                        {
                            let directory_path = PathBuf::from(&rdb_dir).join(&appenddirname);

                            let manifest_filename = format!("{}.manifest", appendfilename);
                            let manifest_filepath = directory_path.join(manifest_filename.clone());

                            if let Ok(manifest) = helper::read_file(manifest_filepath) {
                                if let Some(db_filename) = manifest.split_whitespace().nth(1) {
                                    let db_path = directory_path.join(db_filename);
                                    let encoded = helper::encode_resp_command(&input_arg);
                                    if let Err(error) = config::write_dbfile(db_path, encoded) {
                                        eprintln!("Failed to append command to AOF: {error}");
                                    }
                                }
                            }
                        }

                        if command == "MULTI" {
                            if is_multi {
                                let _ = stream.write_all(b"-ERR MULTI calls can not be nested\r\n").await;
                            } else {
                                is_multi = true;
                                qued_commands.clear();

                                let _ = stream.write_all(b"+OK\r\n").await;
                            }

                            continue;
                        }

                        if command == "EXEC" {
                            if !is_multi {
                                let _ = stream.write_all(b"-ERR EXEC without MULTI\r\n").await;
                                continue;
                            }

                            is_multi = false;

                            let reply = inbuilt::exec::exec(
                                &mut qued_commands,
                                &set_hash,
                                &zadd_list,
                                &watched_keys,
                                &key_versions,
                            );
                            watched_keys.clear();

                            let _ = stream.write_all( reply.as_bytes()).await;
                             
                            continue;
                        }

                        if command == "DISCARD" {
                            if !is_multi {
                                let _ = stream.write_all(b"-ERR DISCARD without MULTI\r\n").await;
                            } else {
                                is_multi = false;
                                qued_commands.clear();
                                watched_keys.clear();

                                let _ = stream.write_all(b"+OK\r\n").await;
                            }

                            continue;
                        }

                        if is_multi {
                            let result = multi(
                                input_arg.clone(),
                                &mut qued_commands
                            );

                            println!("{result}");

                            if stream.write_all(result.as_bytes()).await.is_err() {
                                return;
                            }

                            continue;
                        }

                        match command {
                            "KEYS" => {
                                let response = inbuilt::keys::keys(
                                    &input_arg,
                                    &set_hash,
                                    &rpush_list,
                                    &xadd_ids,
                                );
                                let _ = stream.write_all(response.as_bytes()).await;
                            }
                            "WAIT" => {
                                let response = replica::wait::handle_wait(
                                    &input_arg,
                                    &replication_tx,
                                    &replication_state,
                                    &replication_offset,
                                )
                                .await;
                                let _ = stream.write_all(response.as_bytes()).await;
                            }
                            "INFO" => {
                                let reply = inbuilt::info::info(&input_arg, is_replica);
                                let _ = stream.write_all(reply.as_bytes()).await;
                            }
                            "ACL" => {
                                println!("ACL command received: {:?}", input_arg);
                                if input_arg[1] == "GETUSER".to_owned() {
                                    let acl_string = inbuilt::acl::get_user(&input_arg, &user_password);
                                    let _ = stream.write_all(acl_string.as_bytes()).await;
                                } else if input_arg[1] == "SETUSER".to_owned() {
                                    match inbuilt::acl::set_user(&input_arg, &user_password) {
                                        Some(s) => {
                                            let _ = stream.write_all(s.as_bytes()).await;
                                        }
                                        None => {
                                            let _ = stream.write_all(b"-ERR Failed to set user\r\n").await;
                                        }
                                    }
                                }
                            }
                            "CONFIG" => {
                                let response = inbuilt::config::config_get(
                                    &input_arg,
                                    &rdb_dir,
                                    &rdb_dbfilename,
                                );
                                let _ = stream.write_all(response.as_bytes()).await;
                            }
                            "PING" => {
                                let response = if connection_state.subscriptions.is_empty() {
                                    b"+PONG\r\n".as_slice()
                                } else {
                                    b"*2\r\n$4\r\npong\r\n$0\r\n\r\n".as_slice()
                                };
                                if stream.write_all(response).await.is_err() {
                                    return;
                                }
                            }
                            "PUBLISH" => {
                                if input_arg.len() < 3 {
                                    let _ = stream
                                        .write_all(b"-ERR wrong number of arguments for 'publish' command\r\n")
                                        .await;
                                    continue;
                                }
                                let count = subscriber_counts
                                    .lock()
                                    .unwrap()
                                    .get(&input_arg[1])
                                    .copied()
                                    .unwrap_or(0);
                                let _ = pubsub_tx.send((input_arg[1].clone(), input_arg[2].clone()));
                                let response = format!(":{count}\r\n");
                                let _ = stream.write_all(response.as_bytes()).await;
                            }
                            "REPLCONF" => {
                                if input_arg.get(1).is_some_and(|arg| arg.eq_ignore_ascii_case("ACK")) {
                                    if let (Some(registration), Some(offset)) = (
                                        replica_registration.as_ref(),
                                        input_arg.get(2).and_then(|value| value.parse::<usize>().ok()),
                                    ) {
                                        replica::wait::update_replica_ack(
                                            &replication_state,
                                            registration,
                                            offset,
                                        );
                                    }
                                } else if stream.write_all(b"+OK\r\n").await.is_err() {
                                    return;
                                }
                            }
                            "PSYNC" => {
                                const EMPTY_RDB: &[u8] = &[
                                    0x52, 0x45, 0x44, 0x49, 0x53, 0x30, 0x30, 0x31, 0x31,
                                    0xfe, 0x00, 0xfb, 0x00, 0x00, 0xff,
                                    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
                                ];

                                if stream
                                    .write_all(
                                        b"+FULLRESYNC 8371b4fb1155b71f4a04d3e1bc3e18c4a990aeeb 0\r\n",
                                    )
                                    .await
                                    .is_err()
                                {
                                    return;
                                }

                                let rdb_header = format!("${}\r\n", EMPTY_RDB.len());
                                if stream.write_all(rdb_header.as_bytes()).await.is_err()
                                    || stream.write_all(EMPTY_RDB).await.is_err()
                                {
                                    return;
                                }
                                replica_registration = Some(
                                    replica::wait::register_replica(&replication_state),
                                );
                                is_replica_connection = true;
                            }

                            "ECHO" if input_arg.len() >= 2 => {
                                let msg = &input_arg[1];

                                let response = format!("${}\r\n{}\r\n", msg.len(),msg);

                                if stream.write_all(response.as_bytes()).await.is_err() {
                                    return;
                                }
                            }

                            "SET" | "GET" => {
                                match set_get(
                                    input_arg.clone(),
                                    &set_hash
                                ) {
                                    Some(v) if v == "OK" => {
                                        if command == "SET" {
                                            mark_set_modified(&input_arg, &key_versions);
                                        }
                                        let _ = stream.write_all(b"+OK\r\n").await;
                                    }

                                    Some(v) => {
                                        let response = format!(
                                            "${}\r\n{}\r\n",
                                            v.len(),
                                            v
                                        );

                                        let _ = stream.write_all(
                                            response.as_bytes()
                                        ).await;
                                    }

                                    None => {
                                        let _ = stream.write_all(b"$-1\r\n").await;
                                    }
                                }
                            }

                            "SETBIT" => {
                                match inbuilt::setbit::setbit(&input_arg, &set_hash) {
                                    Ok(original_bit) => {
                                        if let Some(key) = input_arg.get(1) {
                                            mark_modified(key, &key_versions);
                                        }
                                        let response = format!(":{original_bit}\r\n");
                                        let _ = stream.write_all(response.as_bytes()).await;
                                    }
                                    Err(error) => {
                                        let response = format!("-{error}\r\n");
                                        let _ = stream.write_all(response.as_bytes()).await;
                                    }
                                }
                            }

                            "GETBIT" => {
                                match inbuilt::setbit::getbit(&input_arg, &set_hash) {
                                    Ok(bit) => {
                                        let response = format!(":{bit}\r\n");
                                        let _ = stream.write_all(response.as_bytes()).await;
                                    }
                                    Err(error) => {
                                        let response = format!("-{error}\r\n");
                                        let _ = stream.write_all(response.as_bytes()).await;
                                    }
                                }
                            }

                            "STRLEN" => {
                                match inbuilt::setbit::strlen(&input_arg, &set_hash) {
                                    Ok(length) => {
                                        let response = format!(":{length}\r\n");
                                        let _ = stream.write_all(response.as_bytes()).await;
                                    }
                                    Err(error) => {
                                        let response = format!("-{error}\r\n");
                                        let _ = stream.write_all(response.as_bytes()).await;
                                    }
                                }
                            }

                            "BITCOUNT" => {
                                match inbuilt::setbit::bitcount(&input_arg, &set_hash) {
                                    Ok(count) => {
                                        let response = format!(":{count}\r\n");
                                        let _ = stream.write_all(response.as_bytes()).await;
                                    }
                                    Err(error) => {
                                        let response = format!("-{error}\r\n");
                                        let _ = stream.write_all(response.as_bytes()).await;
                                    }
                                }
                            }

                            "BITOP" => {
                                match inbuilt::setbit::bitop(&input_arg, &set_hash) {
                                    Ok(length) => {
                                        if let Some(destination) = input_arg.get(2) {
                                            mark_modified(destination, &key_versions);
                                        }
                                        let response = format!(":{length}\r\n");
                                        let _ = stream.write_all(response.as_bytes()).await;
                                    }
                                    Err(error) => {
                                        let response = format!("-{error}\r\n");
                                        let _ = stream.write_all(response.as_bytes()).await;
                                    }
                                }
                            }

                            "INCR" => {
                                match increment(
                                    input_arg.clone(),
                                    &set_hash
                                ) {
                                    Some(value) => {
                                        if let Some(key) = input_arg.get(1) {
                                            mark_modified(key, &key_versions);
                                        }
                                        let response = format!(
                                            ":{}\r\n",
                                            value
                                        );

                                        let _ = stream.write_all(
                                            response.as_bytes()
                                        ).await;
                                    }

                                    None => {
                                        let _ = stream.write_all(
                                            b"-ERR value is not an integer or out of range\r\n"
                                        ).await;
                                    }
                                }
                            }
                            "TYPE" => {
                                let ret_string = type_checker(input_arg.clone(), &set_hash, &xadd_ids);

                               let _ = stream.write_all(format!("+{}\r\n", ret_string).as_bytes()).await;
                            }
                            "XADD" => {
                                match xadd(input_arg.clone(), &xadd_ids) {
                                    Ok(id) => {
                                        if let Some(key) = input_arg.get(1) {
                                            mark_modified(key, &key_versions);
                                        }
                                        let bulk = format!("${}\r\n{}\r\n", id.len(), id);
                                        let _ = stream.write_all(bulk.as_bytes()).await;
                                    }
                                    Err(msg) => {
                                        let err = format!("-{}\r\n", msg); 
                                        let _ = stream.write_all(err.as_bytes()).await;
                                    }
                                }
                            },
                            "XRANGE" => {
                                match inbuilt::xrange::xrange(input_arg.clone(), &xadd_ids) {
                                    Some(s) => {
                                        let _ =stream.write_all(s.as_bytes()).await;
                                    },
                                    None => {
                                        let _ = stream.write_all("-{}\r\n".as_bytes());
                                    }
                                }
                            },
                            "XREAD" => {
                                match inbuilt::xread::xread(input_arg.clone(), &xadd_ids).await {
                                    Some(s) => {
                                        let _ = stream.write_all(s.as_bytes()).await;
                                    },
                                    None => {
                                        let _ = stream.write_all("-{}\r\n".as_bytes()).await;
                                    }
                                }
                            }
                            "RPUSH" => {
                                match inbuilt::rpush::rpush(input_arg.clone(), &rpush_list) {
                                    Some(s) => {
                                        if let Some(key) = input_arg.get(1) {
                                            mark_modified(key, &key_versions);
                                        }
                                        let _ = stream.write_all(s.as_bytes()).await;
                                        let _ = inbuilt::blpop::blpop_remove(&blpop, &rpush_list,&input_arg[1]);
                                    }
                                    None => { let _ = stream.write_all(b"-\r\n").await; }
                                }
                            }
                            "LRANGE" => {
                                match lrange(input_arg, &rpush_list) {
                                    Some(s) => {
                                        let _ = stream.write_all(s.as_bytes()).await;
                                    },
                                    None => {
                                        let _ = stream.write_all("-{}\r\n".as_bytes()).await;
                                    }
                                }
                            },
                            "LPUSH" => {
                                let modified_key = input_arg.get(1).cloned();
                                match inbuilt::lpush::lpush(input_arg, &rpush_list){
                                    Some(s) => {
                                        if let Some(key) = modified_key.as_deref() {
                                            mark_modified(key, &key_versions);
                                        }
                                        let _ = stream.write_all(s.as_bytes()).await;
                                    },
                                    None => {
                                        let _ = stream.write_all("-{}\r\n".as_bytes()).await;
                                    }
                                }
                            },
                            "LLEN" => {
                                match inbuilt::llen::llen(input_arg, &rpush_list) {
                                    Some(s) => {
                                        println!("{}", s);
                                        let _ = stream.write_all(s.as_bytes()).await;
                                    },
                                    None => {
                                        let _ = stream.write_all("-{}\r\n".as_bytes()).await;
                                    }
                                }
                            },
                            "LPOP" => {
                                let modified_key = input_arg.get(1).cloned();
                                match inbuilt::lpop::lpop(input_arg, &rpush_list) {
                                    Some(s) => {
                                        if let Some(key) = modified_key.as_deref() {
                                            mark_modified(key, &key_versions);
                                        }
                                        println!("{}", s);
                                        let _ = stream.write_all(s.as_bytes()).await;
                                    },
                                    None => {
                                        let _ = stream.write_all("-{}\r\n".as_bytes()).await;
                                    }
                                }
                            },
                            "BLPOP" => {
                                if input_arg.len() < 3 {
                                    let _ = stream
                                        .write_all(b"-ERR wrong number of arguments for 'blpop' command\r\n")
                                        .await;
                                    continue;
                                }

                                let list_name = input_arg[1].clone();
                                let timeout_secs: f64 = match input_arg[2].parse() {
                                    Ok(v) if v >= 0.0 => v,
                                    _ => {
                                        let _ = stream
                                            .write_all(b"-ERR timeout is not a float or out of range\r\n")
                                            .await;
                                        continue;
                                    }
                                };

                                let received = match inbuilt::blpop::blpop_subscribe(&blpop, &rpush_list, &list_name) {
                                    Ok(Some(element)) => Some(element),
                                    Ok(None) => None,
                                    Err(rx) => {
                                        if timeout_secs == 0.0 {
                                            rx.await.ok()
                                        } else {
                                            let dur = std::time::Duration::from_secs_f64(timeout_secs);
                                            match tokio::time::timeout(dur, rx).await {
                                                Ok(Ok(v)) => Some(v),
                                                _ => None,
                                            }
                                        }
                                    }
                                };

                                match received {
                                    Some(element) => {
                                        let reply = format!(
                                            "*2\r\n${}\r\n{}\r\n${}\r\n{}\r\n",
                                            list_name.len(), list_name,
                                            element.len(), element
                                        );
                                        let _ = stream.write_all(reply.as_bytes()).await;
                                    }
                                    None => {
                                        let _ = stream.write_all(b"*-1\r\n").await;
                                    }
                                }
                            },
                            "WATCH" => {
                                match inbuilt::watch::watch(input_arg, &mut watched_keys, &key_versions) {
                                    Some(s) => {
                                        let _ = stream.write_all(s.as_bytes()).await;
                                    },
                                    None => {
                                        let _ = stream.write_all(b"*-1\r\n").await;
                                    }
                                }
                            }
                            "UNWATCH" => {
                                watched_keys.clear();
                                let _ = stream.write_all(b"+OK\r\n").await;
                            },
                            "SUBSCRIBE" => {
                                match inbuilt::sub::subscribe(input_arg, &mut connection_state) {
                                    Some(s) => {
                                        let _ = stream.write_all(s.as_bytes()).await;
                                    },
                                    None => {
                                        let _ = stream.write_all(b"*-1\r\n").await;
                                    }
                                }
                            }
                            "UNSUBSCRIBE" => {
                                let channels: Vec<Option<String>> = if input_arg.len() > 1 {
                                    input_arg[1..].iter().cloned().map(Some).collect()
                                } else if connection_state.subscriptions.is_empty() {
                                    vec![None]
                                } else {
                                    connection_state.subscriptions.iter().cloned().map(Some).collect()
                                };

                                let mut response = String::new();
                                for channel in channels {
                                    if let Some(channel) = channel {
                                        let count = connection_state.unsubscribe(&channel);
                                        response.push_str(&format!(
                                            "*3\r\n$11\r\nunsubscribe\r\n${}\r\n{}\r\n:{}\r\n",
                                            channel.len(),
                                            channel,
                                            count
                                        ));
                                    } else {
                                        response.push_str(&format!(
                                            "*3\r\n$11\r\nunsubscribe\r\n$-1\r\n:{}\r\n",
                                            connection_state.subscriptions.len()
                                        ));
                                    }
                                }
                                let _ = stream.write_all(response.as_bytes()).await;
                            }
                            "QUIT" => {
                                let _ = stream.write_all(b"+OK\r\n").await;
                                return;
                            }
                            "RESET" => {
                                connection_state.clear_subscriptions();
                                watched_keys.clear();
                                is_multi = false;
                                qued_commands.clear();
                                let _ = stream.write_all(b"+RESET\r\n").await;
                            }
                            "ZADD" => {
                                match inbuilt::zadd::zadd(input_arg, &zadd_list) {
                                    Some(s) => {
                                        let _ = stream.write_all(s.as_bytes()).await;
                                    },
                                    None => {
                                        let _ = stream.write_all(b"*:0\r\n").await;
                                    }
                                }
                            }
                            "GEOADD" | "GEODIST" | "GEOHASH" | "GEOPOS" | "GEOSEARCH"
                            | "GEOSEARCH_RO" | "GEOSEARCHSTORE" | "GEORADIUS" | "GEORADIUS_RO"
                            | "GEORADIUSBYMEMBER" | "GEORADIUSBYMEMBER_RO" => {
                                match inbuilt::geo::execute(&input_arg, &zadd_list) {
                                    Ok(response) => {
                                        if let Some(destination) = geo_write_destination(&input_arg) {
                                            mark_modified(destination, &key_versions);
                                        }
                                        let _ = stream.write_all(response.as_bytes()).await;
                                    }
                                    Err(error) => {
                                        let response = format!("-{error}\r\n");
                                        let _ = stream.write_all(response.as_bytes()).await;
                                    }
                                }
                            }
                            "ZCARD" => {
                                match inbuilt::zcard::zcard(input_arg, &zadd_list) {
                                    Some(s) => {
                                        let _ = stream.write_all(s.as_bytes()).await;
                                    },
                                    None => {
                                        let _ = stream.write_all(b"*:0\r\n").await;
                                    }
                                }
                            }
                            "ZRANK" => {
                                match inbuilt::zrank::zrank(input_arg, &zadd_list) {
                                    Some(s) => {
                                        let _ = stream.write_all(s.as_bytes()).await;
                                    },
                                    None => {
                                        let _ = stream.write_all(b"*:0\r\n").await;
                                    }
                                }
                            }
                            "ZRANGE" => {
                                match inbuilt::zrange::zrange(input_arg, &zadd_list) {
                                    Some(s) => {
                                        let _ = stream.write_all(s.as_bytes()).await;
                                    },
                                    None => {
                                        let _ = stream.write_all(b"*:0\r\n").await;
                                    }
                                }
                            }
                            "ZSCORE" => {
                                match inbuilt::zscore::zscore(input_arg, &zadd_list) {
                                    Some(s) => {
                                        let _ = stream.write_all(s.as_bytes()).await;
                                    },
                                    None => {
                                        let _ = stream.write_all(b"$-1\r\n").await;
                                    }
                                }
                            }
                            "ZREM" => {
                                match inbuilt::zrem::zrem(input_arg, &zadd_list) {
                                    Some(s) => {
                                        let _ = stream.write_all(s.as_bytes()).await;
                                    },
                                    None => {
                                        let _ = stream.write_all(b":0\r\n").await;
                                    }
                                }
                            }
                            _ => {
                                let response = format!("-ERR unknown command '{}'\r\n",command);

                                if stream.write_all(response.as_bytes()).await.is_err() {
                                    return;
                                }
                            }
                        }
                    }

                    Err(e) => {
                        println!("Read error from {peer}: {e}");
                        return;
                    }
                }
            }
        });
    }
}
