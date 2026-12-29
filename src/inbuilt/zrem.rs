use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub fn zrem(
    input_arg: Vec<String>,
    zadd_list: &Arc<Mutex<HashMap<String, Vec<Vec<String>>>>>,
) -> Option<String> {
    let args: Vec<&String> = if !input_arg.is_empty()
        && input_arg[0].eq_ignore_ascii_case("ZREM")
    {
        input_arg[1..].iter().collect()
    } else {
        input_arg.iter().collect()
    };

    if args.len() < 2 {
        return Some("-ERR wrong number of arguments for 'zrem' command\r\n".to_string());
    }

    let key = args[0].clone();
    let mut map = match zadd_list.lock() {
        Ok(map) => map,
        Err(_) => return Some("-ERR internal lock poisoned\r\n".to_string()),
    };

    let mut removed = 0;
    let mut set_is_empty = false;

    if let Some(entries) = map.get_mut(&key) {
        for member in args.iter().skip(1) {
            if let Some(index) = entries
                .iter()
                .position(|entry| entry.first().is_some_and(|stored| stored == *member))
            {
                entries.remove(index);
                removed += 1;
            }
        }
        set_is_empty = entries.is_empty();
    }

    if set_is_empty {
        map.remove(&key);
    }

    Some(format!(":{}\r\n", removed))
}