use procfs::process::Process;

pub fn config_get(args: &[String], dir: &str, dbfilename: &str) -> String {
    if args.len() != 3 || !args[1].eq_ignore_ascii_case("GET") {
        return String::from("-ERR syntax error\r\n");
    }

    let (key, value) = if args[2].eq_ignore_ascii_case("dir") {
        ("dir", dir)
    } else if args[2].eq_ignore_ascii_case("dbfilename") {
        ("dbfilename", dbfilename)
    } else if args[2].eq_ignore_ascii_case("appendonly") {
        ("appendonly", "no")
    } else if args[2].eq_ignore_ascii_case("appendonlydir") {
        ("appendonlydir", "appendonlydir")
    } else if args[2].eq_ignore_ascii_case("appendfilename") {
        ("appendfilename", "appendonly.aof")
    } else if args[2].eq_ignore_ascii_case("appendfsync") {
        ("appendfsync", "everysec")
    }else {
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

fn get_redis_cwd(pid: i32) -> procfs::ProcResult<std::path::PathBuf> {
    let process = Process::new(pid)?;
    process.cwd()
}