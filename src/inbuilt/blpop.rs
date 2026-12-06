use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use tokio::sync::oneshot;

pub type BlpopQueues = Arc<Mutex<HashMap<String, VecDeque<oneshot::Sender<String>>>>>;

/// Register a waiter. Returns the Receiver the caller must await.
/// If the list already has an element, we hand it back immediately
/// via an already-satisfied receiver (or the caller can check first).
pub fn register_waiter(
    blpop: &BlpopQueues,
    list_name: &str,
) -> oneshot::Receiver<String> {
    let (tx, rx) = oneshot::channel();
    let mut lock = blpop.lock().unwrap();
    lock.entry(list_name.to_string()).or_default().push_back(tx);
    rx
}

pub fn blpop_remove(blpop: &BlpopQueues, rpush_list: &Arc<Mutex<HashMap<String, Vec<String>>>>, list_name: &str) -> Option<String> {
    // Lock order: blpop first, then rpush_list. Keep this consistent everywhere.
    let mut blpop_lock = blpop.lock().unwrap();
    let mut rpush_lock = rpush_list.lock().unwrap();

    let waiters = blpop_lock.get_mut(list_name)?;
    let list = rpush_lock.get_mut(list_name)?;
    if waiters.is_empty() || list.is_empty() {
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