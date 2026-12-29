use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub fn zcard(
    input_arg: Vec<String>,
    zadd_list: &Arc<Mutex<HashMap<String, Vec<Vec<String>>>>>,
) -> Option<String> {
    let args: Vec<&String> = if !input_arg.is_empty()
        && input_arg[0].eq_ignore_ascii_case("ZCARD")
    {
        input_arg[1..].iter().collect()
    } else {
        input_arg.iter().collect()
    };

    if args.len() != 1 {
        return Some("-ERR wrong number of arguments for 'zcard' command\r\n".to_string());
    }

    let map = match zadd_list.lock() {
        Ok(map) => map,
        Err(_) => return Some("-ERR internal lock poisoned\r\n".to_string()),
    };

    let cardinality = map.get(args[0]).map_or(0, Vec::len);
    Some(format!(":{}\r\n", cardinality))
}
