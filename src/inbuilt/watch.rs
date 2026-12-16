use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub fn watch(input_arg: Vec<String>, watch_list: &Arc<Mutex<Vec<String>>>, _set_hash: &Arc<std::sync::Mutex<HashMap<String, String>>>) -> Option<String> {
    if input_arg.len() < 2 {
        return None;
    }

    println!("{:?}", input_arg);

    // let set_lock = set_hash.lock().unwrap();
    let mut watch_lock = watch_list.lock().unwrap();

    watch_lock.push(input_arg[1].clone());
    Some(String::from("+OK\r\n"))

    // match set_lock.get(&input_arg[1]) {
    //     Some(s) => {
    //         watch_lock.push(s.clone());
    //         return Some(String::from("+OK/r/n"));
    //     },
    //     None => return None
    // }
}