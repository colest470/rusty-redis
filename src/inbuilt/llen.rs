use std::sync::{Arc, Mutex};
use std::collections::HashMap;

use crate::inbuilt::rpush::rpush;

pub fn llen(input_arg: Vec<String>, rpush_list: &Arc<Mutex<HashMap<String, Vec<String>>>>) -> Option<String> {
    let rpush_loc = rpush_list.lock().unwrap();

    if input_arg.len() == 2 {
        match rpush_loc.get(&input_arg[1].clone()) {
            Some(v) => {
                let length = v.len();
                println!("{:?}", v);
                Some(format!(":{}\r\n", length));
            },
            None => {
                Some(String::from(":0\r\n"));
            }
        }
    }

    let mut input_arg2 = input_arg;
    input_arg2[0] = String::from("RPUSH");

    match rpush(input_arg2, rpush_list) {
        Some(s) => {
            Some(s)
        },
        None => {
            None
        }
    }
}