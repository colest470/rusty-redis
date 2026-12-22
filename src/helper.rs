use std::time::{Duration};
use std::thread;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

pub fn parse_command(input: &[u8]) -> Option<Vec<String>> {
    let mut parts = input.split(|&b| b == b'\n');

    // First line: *<count>\r
    let first = parts.next()?;
    let first = strip_cr(first);
    if !first.starts_with(b"*") {
        return None;
    }
    let count: usize = std::str::from_utf8(&first[1..]).ok()?.parse().ok()?;

    let mut args = Vec::with_capacity(count);
    for _ in 0..count {
        // $<len>\r
        let len_line = strip_cr(parts.next()?);
        if !len_line.starts_with(b"$") {
            return None;
        }
        let _len: usize = std::str::from_utf8(&len_line[1..]).ok()?.parse().ok()?;

        // <payload>\r
        let payload = strip_cr(parts.next()?);
        args.push(String::from_utf8(payload.to_vec()).ok()?);
    }

    Some(args)
}

fn strip_cr(line: &[u8]) -> &[u8] {
    if line.last() == Some(&b'\r') { &line[..line.len() - 1] } else { line }
}

pub fn set_timeout<F>(callback: F, delay_ms: u64)
where
    F: FnOnce() + Send + 'static,
{
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(delay_ms));
        callback();
    });
}

pub async fn send_replica_handshake_command(
    master_stream: &mut BufReader<TcpStream>,
    command: &[u8],
    command_name: &str,
) {
    master_stream
        .get_mut()
        .write_all(command)
        .await
        .unwrap_or_else(|error| panic!("Failed to send {command_name} to master: {error}"));

    let mut response = Vec::new();
    let bytes_read = master_stream
        .read_until(b'\n', &mut response)
        .await
        .unwrap_or_else(|error| panic!("Failed to read {command_name} response from master: {error}"));

    if bytes_read == 0 {
        panic!("Master disconnected while waiting for {command_name} response");
    }
}

pub fn encode_resp_command(args: &[String]) -> String {
    let mut out = String::new();
    out.push_str(&format!("*{}\r\n", args.len()));
    for arg in args {
        out.push_str(&format!("${}\r\n{}\r\n", arg.len(), arg));
    }
    out
}