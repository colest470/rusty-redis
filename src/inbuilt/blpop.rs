use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use tokio::sync::oneshot;

pub type BlpopQueues = Arc<Mutex<HashMap<String, VecDeque<oneshot::Sender<String>>>>>;

pub fn register_waiter(blpop: &BlpopQueues, list_name: &str) -> oneshot::Receiver<String> {
    let (tx, rx) = oneshot::channel();
    let mut lock = blpop.lock().unwrap();
    lock.entry(list_name.to_string()).or_default().push_back(tx);
    rx
}

pub fn blpop_remove(blpop: &BlpopQueues, rpush_list: &Arc<Mutex<HashMap<String, Vec<String>>>>, list_name: &str) -> Option<String> {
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