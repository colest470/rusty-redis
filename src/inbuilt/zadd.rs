use std::sync::{Arc, Mutex};
use std::collections::HashMap;

pub fn zadd(input_arg: Vec<String>, zadd_list: &Arc<Mutex<HashMap<String, Vec<Vec<String>>>>>) -> Option<String> {
    let mut zadd_lock = zadd_list.lock().unwrap();

    let key = input_arg[1].clone();

    let rest = &input_arg[2..];
    if rest.len() < 2 || rest.len() % 2 != 0 {
        println!("-ERR wrong number of arguments for 'zadd' command\r\n");
        return None;
    }

    let entries = zadd_lock.entry(key).or_insert_with(Vec::new);

    match zadd_lock.get(&input_arg[1]) {
        Some(v) => {
            println!("{:?}", v[0])
        },
        None => {}
    }

    let mut added_or_changed: i64 = 0;

    for pair in rest.chunks(2) {
        let score_str = &pair[0];
        let member    = &pair[1];

        if score_str.parse::<f64>().is_err() {
            eprint!("-ERR value is not a valid float\r\n");
            return None
        }

        let existing = entries.iter_mut().find(|e| &e[0] == member);

        match existing {
            Some(e) => {
                if &e[1] != score_str {
                    e[1] = score_str.clone();
                    added_or_changed += 1;
                }
            }
            None => {
                entries.push(vec![member.clone(), score_str.clone()]);
                added_or_changed += 1;
            }
        }
    }

    entries.sort_by(|a, b| {
        let sa: f64 = a[1].parse().unwrap_or(0.0);
        let sb: f64 = b[1].parse().unwrap_or(0.0);
        sa.partial_cmp(&sb).unwrap_or(std::cmp::Ordering::Equal)
    });

    Some(format!(":{}\r\n", added_or_changed))
}