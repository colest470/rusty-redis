use std::process::Command;

fn detect_redis_version() -> String {
    if let Ok(output) = Command::new("redis-server").arg("--version").output() {
        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            for part in stdout.split_whitespace() {
                if let Some(ver) = part.strip_prefix("v=") {
                    return ver.to_string();
                }
            }
        }
    }

    "0.0.0".to_string()
}

pub fn info(input_args: &[String], is_replica: bool) -> String {
    let section = input_args
        .get(1)
        .map(|value| value.to_ascii_lowercase());

    let body = match section.as_deref() {
        Some("replication") | None => {
            let role = if is_replica { "slave" } else { "master" };
            let version = detect_redis_version();
            format!(
                "role:{}\r\nredis_version:{}\r\nmaster_replid:8371b4fb1155b71f4a04d3e1bc3e18c4a990aeeb\r\nmaster_repl_offset:0",
                role, version
            )
        }
        _ => String::new(),
    };

    format!("${}\r\n{}\r\n", body.len(), body)
}