use std::sync::{OnceLock, RwLock};
use std::fs::{self, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::PathBuf;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct AppendElements {
    dir: String,
    filename: String,
    pub appendonly: bool,
    pub appenddirname: String,
    pub appendfilename: String,
    pub appendfsync: String,
}

impl Default for AppendElements {
    fn default() -> Self {
        Self {
            dir: String::from("/app"),
            filename: String::from("dbfilename"),
            appendonly: false,
            appenddirname: String::from("appendonlydir"),
            appendfilename: String::from("appendonly.aof"),
            appendfsync: String::from("everysec"),
        }
    }
}

fn append_state() -> &'static RwLock<AppendElements> {
    static APPEND_STATE: OnceLock<RwLock<AppendElements>> = OnceLock::new();
    APPEND_STATE.get_or_init(|| RwLock::new(AppendElements::default()))
}

pub fn config_get(args: &[String], dir: &str, dbfilename: &str,) -> String {
    if args.len() != 3 || !args[1].eq_ignore_ascii_case("GET") {
        return String::from("-ERR syntax error\r\n");
    }

    let (key, value) = if args[2].eq_ignore_ascii_case("dir") {
        ("dir", dir.to_string())
    } else if args[2].eq_ignore_ascii_case("dbfilename") {
        ("dbfilename", dbfilename.to_string())
    } else {
        let append = append_state().read().expect("append_state lock poisoned");
        if args[2].eq_ignore_ascii_case("appendonly") {
            ("appendonly", if append.appendonly { "yes" } else { "no" }.to_string())
        } else if args[2].eq_ignore_ascii_case("appenddirname") {
            ("appenddirname", append.appenddirname.clone())
        } else if args[2].eq_ignore_ascii_case("appendfilename") {
            ("appendfilename", append.appendfilename.clone())
        } else if args[2].eq_ignore_ascii_case("appendfsync") {
            ("appendfsync", append.appendfsync.clone())
        } else {
            return String::from("*0\r\n");
        }
    };

    format!(
        "*2\r\n${}\r\n{}\r\n${}\r\n{}\r\n",
        key.len(),
        key,
        value.len(),
        value,
    )
}

pub fn config_set(
    rdb_dir: String,
    rdb_filename: String,
    appendonly_bool: bool,
    appenddirname: String,
    appendfilename: String,
    appendfsync: String,
) {
    let mut append = append_state().write().expect("append_state lock poisoned");
    append.appendonly = appendonly_bool;
    if !appenddirname.is_empty() {
        append.appenddirname = appenddirname;
    }
    if !appendfilename.is_empty() {
        append.appendfilename = appendfilename;
    }
    if !appendfsync.is_empty() {
        append.appendfsync = appendfsync;
    }
    if !rdb_dir.is_empty() {
        append.dir = rdb_dir;
    }
    if !rdb_filename.is_empty() {
        append.filename = rdb_filename;
    }

    let appendonly = append.appendonly;
    drop(append);

    if appendonly {
        match config_action() {
            Ok(s) => {
                println!("Directory created: {}", s);
            },
            Err(e) => println!("Error creating directory: {e}")
        }
    }
}

pub fn config_action() -> io::Result<String> {
    let append_struct = append_state().read().expect("append lock state poisoned!");

    let target_dir = if append_struct.appendonly {
        PathBuf::from(&append_struct.dir)
            .join(&append_struct.appenddirname)
    } else {
        PathBuf::from(&append_struct.appenddirname)
    };

    fs::create_dir_all(&target_dir).inspect_err(|err| {
        eprintln!("Error creating directory: {err}");
    })?;

    let incremental_filename = format!("{}.1.incr.aof", append_struct.appendfilename);
    let filepath = target_dir.join(&incremental_filename);

    // fs::OpenOptions::new()
    //     .create(true)
    //     .append(true)
    //     .open(&filepath)
    //     .inspect_err(|err| {
    //         eprintln!("Error creating file: {err}");
    //     })?;

    ensure_file(&filepath, &incremental_filename)?;

    let manifest_filename = format!("{}.manifest", append_struct.appendfilename);
    let manifest_filepath = target_dir.join(manifest_filename);

    let manifest_entry = format!("file {incremental_filename} seq 1 type i");
    ensure_file(&manifest_filepath, &manifest_entry)?;

    Ok(target_dir.to_string_lossy().into_owned())
}

fn ensure_file(filepath: &Path, entry: &str) -> io::Result<()> {
    let existed = filepath.exists();

    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(filepath)
        .inspect_err(|err| eprintln!("Error opening manifest: {err}"))?;

    if !existed {
        let mut writer = BufWriter::new(file);
        writeln!(writer, "{entry}")
            .inspect_err(|err| eprintln!("Error writing manifest: {err}"))?;
        writer.flush()?;
    }

    Ok(())
}

pub fn write_dbfile(filepath: PathBuf, contents: String) -> io::Result<()> {
    let file = OpenOptions::new()
    .create(true)
    .append(true)
    .open(filepath)
    .inspect_err(|err| eprintln!("Error opening file: {err}"))?;

    println!("{:?}", contents);

    let mut writer = BufWriter::new(file);
    write!(writer, "{contents}").inspect_err(|err| eprintln!("Error writing to the db file: {err}"))?;
    writer.flush()?;

    Ok(())
}