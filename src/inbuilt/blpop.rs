use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use tokio::sync::oneshot;

pub type BlpopQueues = Arc<Mutex<HashMap<String, VecDeque<oneshot::Sender<String>>>>>;

#[warn(dead_code)]

/// Check-and-register atomically under one pair of locks.
/// - Ok(Some(elem)) -> element already available; reply immediately.
/// - Err(rx)        -> list empty; caller must await `rx`.
/// Lock order: blpop, then rpush_list. Keep this order everywhere.
pub fn blpop_subscribe(
    blpop: &BlpopQueues,
    rpush_list: &Arc<Mutex<HashMap<String, Vec<String>>>>,
    list_name: &str,
) -> Result<Option<String>, oneshot::Receiver<String>> {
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

/// Kept for compatibility / simpler call sites. Not race-free with respect
/// to a concurrent RPUSH — prefer `blpop_subscribe` in the BLPOP handler.
// pub fn register_waiter(blpop: &BlpopQueues, list_name: &str) -> oneshot::Receiver<String> {
//     let (tx, rx) = oneshot::channel();
//     let mut lock = blpop.lock().unwrap();
//     lock.entry(list_name.to_string()).or_default().push_back(tx);
//     rx
// }

/// Called by RPUSH after appending. Hands the popped element to the
/// longest-waiting live client on this list, if any.
pub fn blpop_remove(
    blpop: &BlpopQueues,
    rpush_list: &Arc<Mutex<HashMap<String, Vec<String>>>>,
    list_name: &str,
) -> Option<String> {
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