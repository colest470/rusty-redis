use std::sync::{Arc, Mutex};
use std::collections::{HashMap};

pub fn rpush (input_arg: Vec<String>, rpush_list: &Arc<Mutex<HashMap<String, Vec<String>>>>) -> Option<String> {
    let mut rpush_lock = rpush_list.lock().unwrap();

    let mut rpush_vec: Vec<String> = vec!();

    match rpush_lock.get(&input_arg[1]) {
        Some(v) => {
            rpush_vec = v.clone();
        },
        None => {}
    }

    rpush_vec.push(input_arg[2].clone());
    println!("rpush_vec: {:?}", rpush_vec);

    match rpush_lock.insert(input_arg[1].clone(), rpush_vec.clone()) {
        Some(_v) => {
            println!("_v: {:?}", _v);
            println!("{:?}", rpush_vec);
            return Some(format!(":{}\r\n", rpush_vec.len()));
        },
        None => {
            return Some(String::from(":1\r\n"));
        }
    }
}