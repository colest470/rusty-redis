use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{broadcast, Notify};

use crate::helper;

#[derive(Default)]
pub struct ReplicationState {
    replica_acks: HashMap<u64, usize>,
    next_replica_id: u64,
}

pub type SharedReplicationState = Arc<(Mutex<ReplicationState>, Notify)>;

pub struct ReplicaRegistration {
    id: u64,
    state: SharedReplicationState,
}

impl Drop for ReplicaRegistration {
    fn drop(&mut self) {
        let (replicas, changed) = &*self.state;
        replicas.lock().unwrap().replica_acks.remove(&self.id);
        changed.notify_waiters();
    }
}

pub fn new_replication_state() -> SharedReplicationState {
    Arc::new((Mutex::new(ReplicationState::default()), Notify::new()))
}

pub fn register_replica(state: &SharedReplicationState) -> ReplicaRegistration {
    let (replicas, _) = &**state;
    let mut replicas = replicas.lock().unwrap();
    let id = replicas.next_replica_id;
    replicas.next_replica_id += 1;
    replicas.replica_acks.insert(id, 0);

    ReplicaRegistration {
        id,
        state: Arc::clone(state),
    }
}

pub fn update_replica_ack(
    state: &SharedReplicationState,
    registration: &ReplicaRegistration,
    offset: usize,
) {
    let (replicas, changed) = &**state;
    if let Some(replica_offset) = replicas.lock().unwrap().replica_acks.get_mut(&registration.id) {
        *replica_offset = offset;
        changed.notify_waiters();
    }
}

pub async fn handle_wait(
    args: &[String],
    replication_tx: &broadcast::Sender<Vec<u8>>,
    state: &SharedReplicationState,
    replication_offset: &AtomicUsize,
) -> String {
    if args.len() != 3 {
        return String::from("-ERR wrong number of arguments for 'wait' command\r\n");
    }

    let required = match args[1].parse::<usize>() {
        Ok(value) => value,
        Err(_) => return String::from("-ERR numreplicas is not an integer or out of range\r\n"),
    };
    let timeout_ms = match args[2].parse::<u64>() {
        Ok(value) => value,
        Err(_) => return String::from("-ERR timeout is not an integer or out of range\r\n"),
    };

    let target_offset = replication_offset.load(Ordering::SeqCst);
    let getack = helper::encode_resp_command(&[
        String::from("REPLCONF"),
        String::from("GETACK"),
        String::from("*"),
    ]);
    let _ = replication_tx.send(getack.into_bytes());

    let acknowledged = wait_for_replicas(state, required, target_offset, timeout_ms).await;
    format!(":{acknowledged}\r\n")
}

async fn wait_for_replicas(
    state: &SharedReplicationState,
    required: usize,
    target_offset: usize,
    timeout_ms: u64,
) -> usize {
    let (replicas, changed) = &**state;
    let deadline = (timeout_ms != 0)
        .then(|| tokio::time::Instant::now() + Duration::from_millis(timeout_ms));

    loop {
        let notified = changed.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();

        let acknowledged = replicas
            .lock()
            .unwrap()
            .replica_acks
            .values()
            .filter(|&&offset| offset >= target_offset)
            .count();

        if acknowledged >= required {
            return acknowledged;
        }

        match deadline {
            Some(deadline) => {
                if tokio::time::timeout_at(deadline, notified).await.is_err() {
                    return replicas
                        .lock()
                        .unwrap()
                        .replica_acks
                        .values()
                        .filter(|&&offset| offset >= target_offset)
                        .count();
                }
            }
            None => notified.await,
        }
    }
}
