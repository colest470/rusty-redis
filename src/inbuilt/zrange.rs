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

    let mut loop_range = [input_arg[2].parse::<usize>().unwrap(), input_arg[3].parse::<usize>().unwrap()+1];
    println!("{:?}", loop_range);

    match helper::compute_rank(entries) {
        Some(scored) => {
            println!("{:?}", scored);
            let mut final_vec: Vec<String> = Vec::new();

            if loop_range[1] > scored.len() -1 {
                loop_range[1] = scored.len() - 1;
            }

            for index in loop_range[0]..loop_range[1] {
                final_vec.push(scored[index].1.to_owned());
            }

            return Some(helper::encode_resp_command(&final_vec))
        },
        None => return Some("$-1\r\n".to_string()),
    }
}