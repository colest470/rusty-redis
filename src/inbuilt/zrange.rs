use std::sync::{Arc, Mutex};
use std::collections::HashMap;
use crate::helper;

pub fn zrange(input_arg: Vec<String>, zadd_list: &Arc<Mutex<HashMap<String, Vec<Vec<String>>>>>) -> Option<String> {
    let args: Vec<&String> = if !input_arg.is_empty()
        && input_arg[0].eq_ignore_ascii_case("ZRANGE")
    {
        input_arg[1..].iter().collect()
    } else {
        input_arg.iter().collect()
    };

    if args.len() != 3 {
        return Some("-ERR wrong number of arguments for 'zrange' command\r\n".to_string());
    }

    let key = args[0];
    let start = match args[1].parse::<i64>() {
        Ok(index) => index,
        Err(_) => return Some("-ERR value is not an integer or out of range\r\n".to_string()),
    };
    let stop = match args[2].parse::<i64>() {
        Ok(index) => index,
        Err(_) => return Some("-ERR value is not an integer or out of range\r\n".to_string()),
    };

    let map = match zadd_list.lock() {
        Ok(m) => m,
        Err(_) => return Some("-ERR internal lock poisoned\r\n".to_string()),
    };

    let entries = match map.get(key) {
        Some(v) => v,
        None => return Some("*0\r\n".to_string()),
    };

    match helper::compute_rank(entries) {
        Some(scored) => {
            let len = scored.len() as i128;
            let normalize_index = |index: i64| {
                let index = i128::from(index);
                if index < 0 {
                    (len + index).max(0)
                } else {
                    index
                }
            };

            let start_index = normalize_index(start);
            let stop_index = normalize_index(stop).min(len - 1);

            if start_index >= len || start_index > stop_index {
                return Some(helper::encode_resp_command(&[]));
            }

            let final_vec: Vec<String> = scored[start_index as usize..=stop_index as usize]
                .iter()
                .map(|(_, member)| (*member).to_owned())
                .collect();

            Some(helper::encode_resp_command(&final_vec))
        },
        None => Some(helper::encode_resp_command(&[])),
    }
}