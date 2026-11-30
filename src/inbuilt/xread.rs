use std::{collections::HashMap, sync::{Arc, Mutex}};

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

    format!(
        "*2\r\n{}{}",
        encode_bulk_string(entry_id),
        kvs_resp
    )
}

pub fn xread(input_arg: Vec<String>, xadd_ids: &Arc<Mutex<HashMap<String, Vec<String>>>>) -> Option<String> {
    if input_arg.len() < 4 {
        return Some("*-1\r\n".to_string());
    }

    let stream_key = &input_arg[2];
    let min_id = parse_id(&input_arg[3])?;

    let lock = xadd_ids.lock().unwrap();
    let entries_flat = match lock.get(stream_key) {
        Some(v) if !v.is_empty() => v,
        _ => return Some("*-1\r\n".to_string()),
    };

    // Reconstruct entries: each entry starts with an ID containing '-'
    // followed by key/value pairs until the next entry ID.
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

    if matching_count == 0 {
        return Some("*-1\r\n".to_string());
    }

    let stream_tuple_resp = format!(
        "*2\r\n{}*{}\r\n{}",
        encode_bulk_string(stream_key),
        matching_count,
        matching_entries_resp
    );

    Some(format!("*1\r\n{}", stream_tuple_resp))
}