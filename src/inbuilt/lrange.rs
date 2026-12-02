use std::sync::{Arc, Mutex};
use std::collections::HashMap;

pub fn lrange(input_arg: Vec<String>, rpush_list: &Arc<Mutex<HashMap<String, Vec<String>>>>) -> Option<String> {
    let rpush_lock = rpush_list.lock().unwrap();

    let range_a = input_arg[2].parse::<usize>().unwrap();
    let mut range_b = input_arg[3].parse::<usize>().unwrap();

    match rpush_lock.get(&input_arg[1]) {
        Some(v) => {
            let v_c = v.clone();

            if range_b >= v_c.len() {
                range_b = v_c.len() - 1;
            }

            let slice_range = &v_c[range_a..range_b+1];

            return Some(format_string(slice_range.to_owned()));
        },
        None => {
            return Some(String::from("*0\r\n"));
        }
    }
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