use std::sync::{Arc, Mutex};
use std::collections::{HashMap};

pub fn lpush (input_arg: Vec<String>, rpush_list: &Arc<Mutex<HashMap<String, Vec<String>>>>) -> Option<String> {
    let mut rpush_lock = rpush_list.lock().unwrap();

    let mut rpush_vec: Vec<String> = vec!();

    for element in input_arg[2..].iter() {
        rpush_vec.push(element.clone());
    }

    match rpush_lock.get(&input_arg[1]) {
        Some(v) => {
            for element in v {
                rpush_vec.push(element.clone());
            }
            rpush_vec.reverse();
        },
        None => {}
    }

    match rpush_lock.insert(input_arg[1].clone(), rpush_vec.clone()) {
        Some(_v) => {
            return Some(format!(":{}\r\n", rpush_vec.len()));
        },
        None => {
            return Some(format!(":{}\r\n", rpush_vec.len()));
        }
    }
}