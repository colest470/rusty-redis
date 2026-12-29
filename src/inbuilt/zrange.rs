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

    let key = args[0];

    let map = match zadd_list.lock() {
        Ok(m) => m,
        Err(_) => return Some("-ERR internal lock poisoned\r\n".to_string()),
    };

    let entries = match map.get(key) {
        Some(v) => v,
        None => return Some("$-1\r\n".to_string()),
    };

    let loop_range = [input_arg[2].parse::<i32>().unwrap(), input_arg[3].parse::<i32>().unwrap()];
    println!("{:?}", loop_range);

    match helper::compute_rank(entries) {
        Some(scored) => {
            println!("{:?}", scored);

            for element in loop_range {

            }

            return Some(format!(":{}\r\n", 1))
        },
        None => return Some("$-1\r\n".to_string()),
    }
}