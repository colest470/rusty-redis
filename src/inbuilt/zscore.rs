use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub fn zscore(
    input_arg: Vec<String>,
    zadd_list: &Arc<Mutex<HashMap<String, Vec<Vec<String>>>>>,
) -> Option<String> {
    let args: Vec<&String> = if !input_arg.is_empty()
        && input_arg[0].eq_ignore_ascii_case("ZSCORE")
    {
        input_arg[1..].iter().collect()
    } else {
        input_arg.iter().collect()
    };

    if args.len() != 2 {
        return Some("-ERR wrong number of arguments for 'zscore' command\r\n".to_string());
    }

    let map = match zadd_list.lock() {
        Ok(map) => map,
        Err(_) => return Some("-ERR internal lock poisoned\r\n".to_string()),
    };

    let entries = match map.get(args[0].as_str()) {
        Some(entries) => entries,
        None => return Some("$-1\r\n".to_string()),
    };

    match entries
        .iter()
        .find(|entry| entry.len() >= 2 && entry[0] == *args[1])
    {
        Some(entry) => Some(format!("${}\r\n{}\r\n", entry[1].len(), entry[1])),
        None => Some("$-1\r\n".to_string()),
    }
}