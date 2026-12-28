use std::sync::{Arc, Mutex};
use std::collections::HashMap;

pub fn zadd(input_arg: Vec<String>, zadd_list: &Arc<Mutex<HashMap<String, Vec<Vec<String>>>>>) -> Option<String>{
    println!("{:?}", input_arg);

    let mut zadd_lock = zadd_list.lock().unwrap();

    let mut name_vec = Vec::new();
    let mut value_vec = Vec::new();

    let mut final_vec = Vec::new();

    name_vec.push(input_arg[3].clone());
    value_vec.push(input_arg[2].clone());

    final_vec.push(name_vec);
    final_vec.push(value_vec);

    match zadd_lock.insert(input_arg[1].clone(), final_vec) {
        Some(s) => {
            println!("{:?}", s);

            return Some(String::from(":1\r\n"));
        },
        None => None
    }
}