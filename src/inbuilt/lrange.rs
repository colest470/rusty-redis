use std::sync::{Arc, Mutex};
use std::collections::HashMap;

pub fn lrange(input_arg: Vec<String>, rpush_list: &Arc<Mutex<HashMap<String, Vec<String>>>>) -> Option<String> {
    let rpush_lock = rpush_list.lock().unwrap();

    let range_a = input_arg[2].parse::<isize>().ok()?;
    let range_b = input_arg[3].parse::<isize>().ok()?;

    match rpush_lock.get(&input_arg[1]) {
        Some(v) => {

            let length = v.len() as isize;

            if length == 0 {
                return Some(String::from("*0\r\n"));
            }

            let start = if range_a < 0 {
                length + range_a
            } else {
                range_a
            };

            let end = if range_b < 0 {
                length + range_b
            } else {
                range_b
            };

            // Validate range
            if start >= length || end < 0 || start > end {
                return Some(String::from("*0\r\n"));
            }

            // Clamp indexes to valid boundaries
            let start = start.max(0) as usize;
            let end = end.min(length - 1) as usize;

            let slice_range = &v[start..=end];

            Some(format_string(slice_range.to_vec()))
        },

        // Key doesn't exist
        None => {
            Some(String::from("*0\r\n"))
        }
    }
}


fn format_string(v: Vec<String>) -> String {

    let mut final_string = format!("*{}\r\n", v.len());

    for element in v {

        // Bulk string header with actual byte length
        final_string.push_str(&format!("${}\r\n", element.len()));

        final_string.push_str(&element);
        final_string.push_str("\r\n");
    }

    final_string
}