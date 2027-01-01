use std::path::PathBuf;
use std::time::{Duration};
use std::{io, thread};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use std::fs;
use sha2::{Sha256, Digest};
use hex;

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

pub fn parse_resp_commands(input: &[u8]) -> Option<Vec<Vec<String>>> {
    let mut offset = 0;
    let mut commands = Vec::new();

    while offset < input.len() {
        let array_header = read_resp_line(input, &mut offset)?;
        let count = std::str::from_utf8(array_header.strip_prefix(b"*")?)
            .ok()?
            .parse::<usize>()
            .ok()?;
        let mut args = Vec::with_capacity(count);

        for _ in 0..count {
            let bulk_header = read_resp_line(input, &mut offset)?;
            let length = std::str::from_utf8(bulk_header.strip_prefix(b"$")?)
                .ok()?
                .parse::<usize>()
                .ok()?;
            let end = offset.checked_add(length)?;
            if end + 2 > input.len() || &input[end..end + 2] != b"\r\n" {
                return None;
            }
            args.push(String::from_utf8(input[offset..end].to_vec()).ok()?);
            offset = end + 2;
        }

        commands.push(args);
    }

    Some(commands)
}

fn read_resp_line<'a>(input: &'a [u8], offset: &mut usize) -> Option<&'a [u8]> {
    let remaining = input.get(*offset..)?;
    let line_end = remaining.windows(2).position(|window| window == b"\r\n")?;
    let line = &remaining[..line_end];
    *offset += line_end + 2;
    Some(line)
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

pub async fn read_replica_snapshot(master_stream: &mut BufReader<TcpStream>) {
    let mut header = Vec::new();
    let bytes_read = master_stream
        .read_until(b'\n', &mut header)
        .await
        .unwrap_or_else(|error| panic!("Failed to read RDB snapshot header: {error}"));

    if bytes_read == 0 {
        panic!("Master disconnected while sending RDB snapshot header");
    }

    let header = strip_cr(&header[..header.len() - 1]);
    let snapshot_len = header
        .strip_prefix(b"$")
        .and_then(|length| std::str::from_utf8(length).ok())
        .and_then(|length| length.parse::<usize>().ok())
        .unwrap_or_else(|| panic!("Invalid RDB snapshot length header"));

    let mut snapshot = vec![0; snapshot_len];
    master_stream
        .read_exact(&mut snapshot)
        .await
        .unwrap_or_else(|error| panic!("Failed to read RDB snapshot: {error}"));
}

pub async fn read_resp_command(stream: &mut BufReader<TcpStream>) -> Option<(Vec<String>, usize)> {
    let mut line = Vec::new();
    if stream.read_until(b'\n', &mut line).await.ok()? == 0 {
        return None;
    }

    let mut total_bytes = line.len();
    let header = strip_cr(line.strip_suffix(b"\n")?);
    let count = std::str::from_utf8(header.strip_prefix(b"*")?).ok()?.parse::<usize>().ok()?;
    let mut args = Vec::with_capacity(count);

    for _ in 0..count {
        line.clear();
        if stream.read_until(b'\n', &mut line).await.ok()? == 0 {
            return None;
        }
        total_bytes += line.len();
        let length_header = strip_cr(line.strip_suffix(b"\n")?);
        let length = std::str::from_utf8(length_header.strip_prefix(b"$")?)
            .ok()?
            .parse::<usize>()
            .ok()?;

        let mut payload = vec![0; length + 2];
        stream.read_exact(&mut payload).await.ok()?;
        total_bytes += payload.len();
        if !payload.ends_with(b"\r\n") {
            return None;
        }
        payload.truncate(length);
        args.push(String::from_utf8(payload).ok()?);
    }

    Some((args, total_bytes))
}

pub fn encode_resp_command(args: &[String]) -> String {
    let mut out = String::new();
    out.push_str(&format!("*{}\r\n", args.len()));
    for arg in args {
        out.push_str(&format!("${}\r\n{}\r\n", arg.len(), arg));
    }
    out
}

pub fn encode_fields(fields: &[(String, Vec<String>)]) -> String {
    let mut out = String::new();
    out.push_str(&format!("*{}\r\n", fields.len()));
    for (name, values) in fields {
        out.push_str("*2\r\n");
        out.push_str(&format!("${}\r\n{}\r\n", name.len(), name));
        out.push_str(&format!("*{}\r\n", values.len()));
        for v in values {
            out.push_str(&format!("${}\r\n{}\r\n", v.len(), v));
        }
    }
    out
}

pub fn sha256_hex(input: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input);
    let digest = hasher.finalize();
    hex::encode(digest)
}

pub fn append_args(args: &[String]) -> (bool, String, String, String) {
    let mut appendonly_bool: bool = false;
    let mut appenddirname = String::new();
    let mut appendfilename = String::new();
    let mut appendfsync = String::new();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--appendonly" => {
                if let Some(val) = args.get(i + 1) {
                    match val.as_str() {
                        "yes" => appendonly_bool = true,
                        "no" => appendonly_bool = false,
                        other => eprintln!("Invalid --appendonly value: {other}"),
                    }
                    i += 1;
                }
            }
            "--appenddirname" => {
                if let Some(val) = args.get(i + 1) {
                    appenddirname = val.clone();
                    i += 1;
                }
            }
            "--appendfilename" => {
                if let Some(val) = args.get(i + 1) {
                    appendfilename = val.clone();
                    i += 1;
                }
            }
            "--appendfsync" => {
                if let Some(val) = args.get(i + 1) {
                    appendfsync = val.clone();
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }

    (appendonly_bool, appenddirname, appendfilename, appendfsync)
}

pub fn read_file(filepath: PathBuf) -> io::Result<String> {
    let content = fs::read_to_string(filepath.as_os_str()).inspect_err(|err| eprint!("Error reading file: {err}"))?;

    Ok(content)
} 

pub fn compute_rank<'a>(entries: &'a [Vec<String>]) -> Option<Vec<(f64, &'a str)>> {
    let mut scored: Vec<(f64, &'a str)> = Vec::with_capacity(entries.len());

    for entry in entries {
        if entry.len() < 2 {
            continue;
        }
        
        let m = entry[0].as_str(); 
        
        let score = match entry[1].parse::<f64>() {
            Ok(s) if !s.is_nan() => s,
            _ => continue,
        };
        
        scored.push((score, m));
    }

    if scored.is_empty() {
        return None;
    }

    scored.sort_by(|a, b| {
        a.0.total_cmp(&b.0)
            .then_with(|| a.1.cmp(b.1))
    });

    Some(scored)
}
