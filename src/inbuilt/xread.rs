use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

fn parse_id(id: &str) -> Option<(u128, u128)> {
    let (ms_str, seq_str) = id.split_once('-')?;
    Some((ms_str.parse().ok()?, seq_str.parse().ok()?))
}

fn encode_bulk_string(s: &str) -> String {
    format!("${}\r\n{}\r\n", s.len(), s)
}

fn encode_entry(entry_id: &str, kvs: &[String]) -> String {
    let mut kvs_resp = format!("*{}\r\n", kvs.len());
    for item in kvs {
        kvs_resp.push_str(&encode_bulk_string(item));
    }

    format!("*2\r\n{}{}", encode_bulk_string(entry_id), kvs_resp)
}

fn read_streams(
    rest: &[String],
    xadd_ids: &Arc<Mutex<HashMap<String, Vec<String>>>>,
) -> Option<String> {
    if rest.is_empty() || rest.len() % 2 != 0 {
        return Some("*-1\r\n".to_string());
    }

    let mid = rest.len() / 2;
    let keys = &rest[..mid];
    let ids = &rest[mid..];

    let lock = xadd_ids.lock().unwrap();
    let mut streams_resp = String::new();
    let mut stream_count = 0usize;

    for (stream_key, min_id_str) in keys.iter().zip(ids.iter()) {
        let Some(min_id) = parse_id(min_id_str) else {
            continue;
        };

        let Some(entries_flat) = lock.get(stream_key) else {
            continue;
        };

        let mut matching_entries_resp = String::new();
        let mut matching_count = 0usize;

        let mut i = 0;
        while i < entries_flat.len() {
            let entry_id = &entries_flat[i];
            let mut j = i + 1;
            while j < entries_flat.len() && !entries_flat[j].contains('-') {
                j += 1;
            }

            let kvs = &entries_flat[i + 1..j];

            if let Some(parsed_entry_id) = parse_id(entry_id) {
                if parsed_entry_id > min_id {
                    matching_entries_resp.push_str(&encode_entry(entry_id, kvs));
                    matching_count += 1;
                }
            }

            i = j;
        }

        if matching_count > 0 {
            streams_resp.push_str(&format!(
                "*2\r\n{}*{}\r\n{}",
                encode_bulk_string(stream_key),
                matching_count,
                matching_entries_resp
            ));
            stream_count += 1;
        }
    }

    if stream_count == 0 {
        None
    } else {
        Some(format!("*{}\r\n{}", stream_count, streams_resp))
    }
}

fn resolve_dollar_ids(
    rest: &mut [String],
    xadd_ids: &Arc<Mutex<HashMap<String, Vec<String>>>>,
) {
    let mid = rest.len() / 2;
    let stream_keys: Vec<String> = rest[..mid].to_vec();

    let lock = xadd_ids.lock().unwrap();

    for i in mid..rest.len() {
        if rest[i] != "$" {
            continue;
        }

        let stream_key = &stream_keys[i - mid];

        let mut max_id = (0u128, 0u128);

        if let Some(entries_flat) = lock.get(stream_key) {
            let mut j = 0;
            while j < entries_flat.len() {
                if let Some(id) = parse_id(&entries_flat[j]) {
                    if id > max_id {
                        max_id = id;
                    }
                }

                j += 1;
                while j < entries_flat.len() && !entries_flat[j].contains('-') {
                    j += 1;
                }
            }
        }

        rest[i] = format!("{}-{}", max_id.0, max_id.1);
    }
}

pub async fn xread(input_arg: Vec<String>, xadd_ids: &Arc<Mutex<HashMap<String, Vec<String>>>>) -> Option<String> {
    let mut i = 1;
    let mut timeout_ms: Option<u64> = None;
    let mut rest: &[String] = &[];

    while i < input_arg.len() {
        if input_arg[i].eq_ignore_ascii_case("block") {
            timeout_ms = input_arg
                .get(i + 1)
                .and_then(|value| value.parse::<u64>().ok());
            i += 2;
        } else if input_arg[i].eq_ignore_ascii_case("streams") {
            rest = input_arg.get(i + 1..).unwrap_or(&[]);
            break;
        } else {
            i += 1;
        }
    }

    if rest.is_empty() || rest.len() % 2 != 0 {
        return Some("*-1\r\n".to_string());
    }

    // Resolve $ only once, when this XREAD command arrives. Subsequent polling
    // must keep the original stream snapshot instead of treating $ as a new ID.
    let mut snapshot_rest = rest.to_vec();
    resolve_dollar_ids(&mut snapshot_rest, xadd_ids);

    if let Some(response) = read_streams(&snapshot_rest, xadd_ids) {
        return Some(response);
    }

    let Some(timeout_ms) = timeout_ms else {
        return Some("*-1\r\n".to_string());
    };

    let deadline = if timeout_ms == 0 {
        None
    } else {
        Some(tokio::time::Instant::now() + tokio::time::Duration::from_millis(timeout_ms))
    };

    loop {
        tokio::time::sleep(tokio::time::Duration::from_millis(10)).await;

        if let Some(response) = read_streams(&snapshot_rest, xadd_ids) {
            return Some(response);
        }

        if let Some(deadline) = deadline {
            if tokio::time::Instant::now() >= deadline {
                return Some("*-1\r\n".to_string());
            }
        }
    }
}