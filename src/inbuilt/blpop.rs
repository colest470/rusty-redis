use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use tokio::sync::oneshot;

#[warn(dead_code)]

pub fn blpop_subscribe(blpop: &Arc<Mutex<HashMap<String, VecDeque<oneshot::Sender<String>>>>>, rpush_list: &Arc<Mutex<HashMap<String, Vec<String>>>>, list_name: &str) -> Result<Option<String>, oneshot::Receiver<String>> {
    let mut blpop_lock = blpop.lock().unwrap();
    let mut rpush_lock = rpush_list.lock().unwrap();

    if let Some(list) = rpush_lock.get_mut(list_name) {
        if !list.is_empty() {
            let elem = list.remove(0);
            if list.is_empty() {
                rpush_lock.remove(list_name);
            }
            return Ok(Some(elem));
        }
    }

    let (tx, rx) = oneshot::channel();
    blpop_lock
        .entry(list_name.to_string())
        .or_default()
        .push_back(tx);
    Err(rx)
}

pub fn blpop_remove(blpop: &Arc<Mutex<HashMap<String, VecDeque<oneshot::Sender<String>>>>>, rpush_list: &Arc<Mutex<HashMap<String, Vec<String>>>>, list_name: &str) -> Option<String> {
    let mut blpop_lock = blpop.lock().unwrap();
    let mut rpush_lock = rpush_list.lock().unwrap();

    let waiters = blpop_lock.get_mut(list_name)?;

    // Drop senders whose receivers are gone (timed-out / disconnected clients).
    while let Some(front) = waiters.front() {
        if front.is_closed() {
            waiters.pop_front();
        } else {
            break;
        }
    }

    if waiters.is_empty() {
        blpop_lock.remove(list_name);
        return None;
    }

    let list = rpush_lock.get_mut(list_name)?;
    if list.is_empty() {
        return None;
    }

    let element = list.remove(0);
    let tx = waiters.pop_front().unwrap();

    if waiters.is_empty() {
        blpop_lock.remove(list_name);
    }
    if list.is_empty() {
        rpush_lock.remove(list_name);
    }

    let _ = tx.send(element.clone());
    Some(element)
}
