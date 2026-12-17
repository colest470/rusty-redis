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

pub fn info() -> String {
    let version = detect_redis_version();
    let body = format!("${}\r\nredis_version:{}\r\n", version.len(), version);
    
    format!("${}\r\n{}\r\n", body.len(), body)
}