use procfs::process::Process;
use std::path::PathBuf;

pub fn config_get(args: &[String], dir: &str, dbfilename: &str) -> String {
    if args.len() != 3 || !args[1].eq_ignore_ascii_case("GET") {
        return String::from("-ERR syntax error\r\n");
    }

    let (key, value) = if args[2].eq_ignore_ascii_case("dir") {
        ("dir", dir.to_string())    
    } else if args[2].eq_ignore_ascii_case("dbfilename") {
        ("dbfilename", dbfilename.to_string())
    } else if args[2].eq_ignore_ascii_case("appendonly") {
        ("appendonly", "no".to_string())
    } else if args[2].eq_ignore_ascii_case("appenddirname") {
        ("appenddirname", "appendonlydir".to_string())
    } else if args[2].eq_ignore_ascii_case("appendfilename") {
        ("appendfilename", "appendonly.aof".to_string())
    } else if args[2].eq_ignore_ascii_case("appendfsync") {
        ("appendfsync", "everysec".to_string())
    } else {
        return String::from("*0\r\n");
    };

    format!(
        "*2\r\n${}\r\n{}\r\n${}\r\n{}\r\n",
        key.len(),
        key,
        value.len(),
        value,
    )
}

fn get_redis_cwd() -> String {
    let pid = std::process::id() as i32;
    match get_process_cwd(pid) {
        Ok(path) => path.to_string_lossy().into_owned(),
        Err(_) => String::from("."),
    }
}

fn get_process_cwd(pid: i32) -> procfs::ProcResult<PathBuf> {
    let process = Process::new(pid)?;
    process.cwd()
}