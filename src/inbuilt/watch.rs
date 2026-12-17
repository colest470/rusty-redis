use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub type KeyVersions = Arc<Mutex<HashMap<String, u64>>>;

pub fn watch(input_arg: Vec<String>, watched_keys: &mut HashMap<String, u64>, key_versions: &KeyVersions) -> Option<String> {
    if input_arg.len() < 2 {
        return None;
    }

    let versions = key_versions.lock().unwrap();
    for key in input_arg.iter().skip(1) {
        watched_keys
            .entry(key.clone())
            .or_insert_with(|| *versions.get(key).unwrap_or(&0));
    }

    Some(String::from("+OK\r\n"))
}

pub fn mark_modified(key: &str, key_versions: &KeyVersions) {
    let mut versions = key_versions.lock().unwrap();
    let version = versions.entry(key.to_string()).or_insert(0);
    *version = version.wrapping_add(1);
}

pub fn mark_set_modified(input_args: &[String], key_versions: &KeyVersions) {
    let mut i = 1;
    while i + 1 < input_args.len() {
        let key = &input_args[i];
        if matches!(key.to_uppercase().as_str(), "EX" | "PX") {
            break;
        }
        mark_modified(key, key_versions);
        i += 2;
        if i < input_args.len() && matches!(input_args[i].to_uppercase().as_str(), "EX" | "PX") {
            i += 2;
        }
    }
}