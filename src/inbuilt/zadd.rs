use std::sync::{Arc, Mutex};
use std::collections::HashMap;

pub fn zadd(
    input_arg: Vec<String>,
    zadd_list: &Arc<Mutex<HashMap<String, Vec<Vec<String>>>>>,
) -> Option<String> {
    let mut zadd_lock = zadd_list.lock().unwrap();

    let key = input_arg[1].clone();

    let rest = &input_arg[2..];
    if rest.len() < 2 || rest.len() % 2 != 0 {
        return Some(String::from("-ERR wrong number of arguments for 'zadd' command\r\n"));
    }

    let entries = zadd_lock.entry(key).or_insert_with(Vec::new);

    let mut added: i64 = 0;

    for pair in rest.chunks(2) {
        let score_str = &pair[0];
        let member    = &pair[1];

        if score_str.parse::<f64>().is_err() {
            return Some(String::from("-ERR value is not a valid float\r\n"));
        }

        if let Some(e) = entries.iter_mut().find(|e| &e[0] == member) {
            // Existing member — update score, does NOT count as added
            e[1] = score_str.clone();
        } else {
            // New member — counts toward reply
            entries.push(vec![member.clone(), score_str.clone()]);
            added += 1;
        }
    }

    entries.sort_by(|a, b| {
        let sa: f64 = a[1].parse().unwrap_or(0.0);
        let sb: f64 = b[1].parse().unwrap_or(0.0);
        sa.partial_cmp(&sb).unwrap_or(std::cmp::Ordering::Equal)
    });

    Some(format!(":{}\r\n", added))
}