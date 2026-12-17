use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use super::increment::increment;
use super::set_get::set_get;

pub fn exec(
    qued_commands: &mut Vec<String>,
    set_hash: &Arc<Mutex<HashMap<String, String>>>,
    watch_list: &Arc<Mutex<Vec<String>>>,
    dirty_keys: &Arc<Mutex<HashSet<String>>>,
) -> String {
    let mut out = format!("*{}\r\n", qued_commands.len());

    {
        let mut watch_lock = watch_list.lock().unwrap();
        let mut dirty_lock = dirty_keys.lock().unwrap();

        let is_conflicted = watch_lock
            .iter()
            .any(|watched_key| dirty_lock.contains(watched_key));

        if is_conflicted {
            qued_commands.clear();
            watch_lock.clear();
            dirty_lock.clear();
            return String::from("*-1\r\n");
        }

        watch_lock.clear();
        dirty_lock.clear();
    }

    for line in qued_commands.drain(..) {
        let args: Vec<String> = line
            .split_whitespace()
            .map(String::from)
            .collect();

        match args.first().map(String::as_str) {
            Some("SET") => {
                match set_get(args, set_hash) {
                    Some(_) => out.push_str("+OK\r\n"),
                    None => out.push_str("-ERR command failed\r\n"),
                }
            }

            Some("GET") => {
                match set_get(args, set_hash) {
                    Some(v) => {
                        out.push_str(&format!("${}\r\n{}\r\n", v.len(), v));
                    }
                    None => out.push_str("$-1\r\n"),
                }
            }

            Some("INCR") => {
                match increment(args, set_hash) {
                    Some(v) => out.push_str(&format!(":{}\r\n", v)),
                    None => out.push_str("-ERR value is not an integer or out of range\r\n"),
                }
            }

            _ => out.push_str("-ERR unknown command\r\n"),
        }
    }

    out
}