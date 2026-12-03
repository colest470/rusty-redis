use std::sync::{Arc, Mutex};
use std::collections::HashMap;

pub fn lpop(input_arg: Vec<String>, rpush_list: &Arc<Mutex<HashMap<String, Vec<String>>>>) -> Option<String> {
    let mut rpush_lock = rpush_list.lock().unwrap();

    if input_arg.len() == 2 {
        match rpush_lock.get(&input_arg[1]) {
            Some(v) => {
                let res = v[0].clone();
                return Some(format!("${}\r\n{}\r\n", res.len(), res));
            },
            None => {
                return Some(String::from("$-1\r\n"));
            }
        }
    }

    if input_arg.len() == 3 {
        let count = match input_arg[2].parse::<isize>() {
            Ok(n) => n,
            Err(_) => return Some(String::from("-ERR value is not an integer or out of range\r\n")),
        };

        if count < 0 {
            return Some(String::from("-ERR value is out of range, must be positive\r\n"));
        }
        if count == 0 {
            return Some(String::from("*0\r\n"));
        }

        let count = count as usize;

        match rpush_lock.get_mut(&input_arg[1]) {
            Some(v) => {
                if v.is_empty() {
                    return Some(String::from("*-1\r\n"));
                }
                let take = count.min(v.len());
                let popped: Vec<String> = v.drain(0..take).collect();

                match rpush_lock.insert(input_arg[1].clone(), popped.clone()) {
                    Some(_s) => {
                        return Some(format_string(popped));
                    },
                    None => {
                        return None;
                    }
                }
            },
            None => {
                return Some(String::from("*-1\r\n"));
            }
        }
    }

    Some(String::from("-ERR wrong number of arguments for 'lpop' command\r\n"))
}

fn format_string(v: Vec<String>) -> String {
    let length = v.len();
    let mut final_string = format!("*{}\r\n", length);

    for element in v {
        final_string.push_str(format!("${}\r\n", element.len()).as_str());
        final_string.push_str(element.as_str());
        final_string.push_str("\r\n");
    }
    final_string
}