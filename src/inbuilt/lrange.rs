use std::sync::{Arc, Mutex};
use std::collections::HashMap;

pub fn lrange(input_arg: Vec<String>, rpush_list: &Arc<Mutex<HashMap<String, Vec<String>>>>) -> Option<String> {
    let rpush_lock = rpush_list.lock().unwrap();

    let start_arg = input_arg[2].parse::<isize>().unwrap();
    let stop_arg  = input_arg[3].parse::<isize>().unwrap();

    match rpush_lock.get(&input_arg[1]) {
        Some(v) => {
            let v_c = v.clone();
            let len = v_c.len() as isize;

            if len == 0 {
                return Some(String::from("*0\r\n"));
            }

            let mut range_a = if start_arg < 0 { len + start_arg } else { start_arg };
            let mut range_b = if stop_arg  < 0 { len + stop_arg  } else { stop_arg  };

            if range_a < 0 { range_a = 0; }
            if range_b < 0 { range_b = 0; }
            if range_b >= len { range_b = len - 1; }

            if range_a > range_b || range_a >= len {
                return Some(String::from("*0\r\n"));
            }

            let slice_range = &v_c[range_a as usize..=range_b as usize];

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