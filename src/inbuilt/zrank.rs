use std::sync::{Arc, Mutex};
use std::collections::HashMap;

use crate::helper;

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

    match helper::compute_rank(entries) {
        Some(scored) => {
            let rank = match scored
                .iter()
                .enumerate()
                .find(|(_idx, (_score, m))| m.to_owned() == member)
                .map(|(idx, _)| idx) {
                    Some(u) => {
                        u
                    },
                    None => return Some("$-1\r\n".to_string()),
                };

            Some(format!(":{}\r\n", rank))
        },
        None => Some("*0\r\n".to_string()),
    }

    // match helper::compute_rank(entries, member) {
    //     Some(rank) => Some(format!(":{}\r\n", rank)),
    //     None => Some("$-1\r\n".to_string()),
    // }
}