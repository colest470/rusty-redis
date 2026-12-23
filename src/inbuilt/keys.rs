use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

pub fn keys(
    args: &[String],
    string_values: &Arc<Mutex<HashMap<String, String>>>,
    lists: &Arc<Mutex<HashMap<String, Vec<String>>>>,
    streams: &Arc<Mutex<HashMap<String, Vec<String>>>>,
) -> String {
    let Some(pattern) = args.get(1) else {
        return String::from("-ERR wrong number of arguments for 'keys' command\r\n");
    };
    if args.len() != 2 {
        return String::from("-ERR wrong number of arguments for 'keys' command\r\n");
    }

    let mut matching_keys = BTreeSet::new();
    matching_keys.extend(
        string_values
            .lock()
            .unwrap()
            .keys()
            .filter(|key| matches_pattern(key, pattern))
            .cloned(),
    );
    matching_keys.extend(
        lists
            .lock()
            .unwrap()
            .keys()
            .filter(|key| matches_pattern(key, pattern))
            .cloned(),
    );
    matching_keys.extend(
        streams
            .lock()
            .unwrap()
            .keys()
            .filter(|key| matches_pattern(key, pattern))
            .cloned(),
    );

    let mut response = format!("*{}\r\n", matching_keys.len());
    for key in matching_keys {
        response.push_str(&format!("${}\r\n{}\r\n", key.len(), key));
    }
    response
}

fn matches_pattern(value: &str, pattern: &str) -> bool {
    let value = value.as_bytes();
    let pattern = pattern.as_bytes();
    let (mut value_index, mut pattern_index) = (0, 0);
    let mut last_star = None;
    let mut star_value_index = 0;

    while value_index < value.len() {
        if pattern_index < pattern.len()
            && (pattern[pattern_index] == b'?' || pattern[pattern_index] == value[value_index])
        {
            value_index += 1;
            pattern_index += 1;
        } else if pattern_index < pattern.len() && pattern[pattern_index] == b'*' {
            last_star = Some(pattern_index);
            pattern_index += 1;
            star_value_index = value_index;
        } else if let Some(star_index) = last_star {
            star_value_index += 1;
            value_index = star_value_index;
            pattern_index = star_index + 1;
        } else {
            return false;
        }
    }

    pattern[pattern_index..].iter().all(|byte| *byte == b'*')
}
