use std::sync::{Arc, Mutex};
use std::collections::HashMap;

pub fn zrank(input_arg: Vec<String>, zadd_list: &Arc<Mutex<HashMap<String, Vec<Vec<String>>>>>) -> Option<String> {
    let args: Vec<&String> = if !input_arg.is_empty()
        && input_arg[0].eq_ignore_ascii_case("ZRANK")
    {
        input_arg[1..].iter().collect()
    } else {
        input_arg.iter().collect()
    };

    if args.len() != 2 {
        return Some("-ERR wrong number of arguments for 'zrank' command\r\n".to_string());
    }

    let key = args[0];
    let member = args[1];

    let map = match zadd_list.lock() {
        Ok(m) => m,
        Err(_) => return Some("-ERR internal lock poisoned\r\n".to_string()),
    };

    let entries = match map.get(key) {
        Some(v) => v,
        None => return Some("$-1\r\n".to_string()),
    };

    let mut scored: Vec<(f64, &String)> = Vec::with_capacity(entries.len());
    for entry in entries {
        if entry.len() < 2 {
            continue;
        }
        let m = &entry[0];
        let score = match entry[1].parse::<f64>() {
            Ok(s) => s,
            Err(_) => continue,
        };
        scored.push((score, m));
    }

    scored.sort_by(|a, b| {
        a.0.partial_cmp(&b.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.1.cmp(b.1))
    });

    for (idx, (_score, m)) in scored.iter().enumerate() {
        if *m == member {
            return Some(format!(":{}\r\n", idx));
        }
    }

    Some("$-1\r\n".to_string())
}