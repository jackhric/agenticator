use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};

use agt_domain::kernel::Seq;
use tokio::sync::broadcast;
use tokio::sync::broadcast::error::RecvError;

use crate::store::{Change, ChangeLog, StoreError};

#[derive(Debug)]
pub struct Broadcaster {
    tx: broadcast::Sender<Change>,
    published: Mutex<Seq>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("subscriber fell behind; resubscribe from seq {}", resume_from.0)]
pub struct Lagged {
    pub resume_from: Seq,
}

#[derive(Debug)]
pub struct Subscription {
    backlog: VecDeque<Change>,
    rx: broadcast::Receiver<Change>,
    last: Seq,
}

impl Broadcaster {
    #[must_use]
    pub fn new(capacity: usize, start: Seq) -> Self {
        let (tx, _) = broadcast::channel(capacity);
        Self {
            tx,
            published: Mutex::new(start),
        }
    }

    /// Publishes every change the log holds beyond the last one published.
    /// Call it after each write.
    pub fn pump(&self, log: &dyn ChangeLog) -> Result<usize, StoreError> {
        let mut published = self
            .published
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let changes = log.changes_since(*published)?;
        let count = changes.len();
        for change in changes {
            *published = change.seq;
            let _no_subscribers = self.tx.send(change);
        }
        drop(published);
        Ok(count)
    }

    /// Replays everything after `since` from the log, then continues live.
    pub fn subscribe(&self, log: &dyn ChangeLog, since: Seq) -> Result<Subscription, StoreError> {
        let rx = self.tx.subscribe();
        let backlog = log.changes_since(since)?;
        Ok(Subscription {
            backlog: backlog.into(),
            rx,
            last: since,
        })
    }
}

impl Subscription {
    /// `None` means the broadcaster is gone.
    pub async fn next(&mut self) -> Option<Result<Change, Lagged>> {
        if let Some(change) = self.backlog.pop_front() {
            self.last = change.seq;
            return Some(Ok(change));
        }
        loop {
            match self.rx.recv().await {
                Ok(change) if change.seq > self.last => {
                    self.last = change.seq;
                    return Some(Ok(change));
                }
                Ok(_) => {}
                Err(RecvError::Lagged(_)) => {
                    return Some(Err(Lagged {
                        resume_from: self.last,
                    }));
                }
                Err(RecvError::Closed) => return None,
            }
        }
    }

    #[must_use]
    pub const fn last_seq(&self) -> Seq {
        self.last
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::store::{ChangeOp, Entity};

    #[derive(Default)]
    struct MemoryLog(Mutex<Vec<Change>>);

    impl MemoryLog {
        fn append(&self, id: &str) {
            let mut log = self.0.lock().unwrap();
            let seq = Seq(u64::try_from(log.len()).unwrap() + 1);
            log.push(Change {
                seq,
                entity: Entity::Task,
                id: id.to_owned(),
                op: ChangeOp::Insert,
            });
        }
    }

    impl ChangeLog for MemoryLog {
        fn changes_since(&self, seq: Seq) -> Result<Vec<Change>, StoreError> {
            Ok(self
                .0
                .lock()
                .unwrap()
                .iter()
                .filter(|c| c.seq > seq)
                .cloned()
                .collect())
        }

        fn last_seq(&self) -> Result<Seq, StoreError> {
            Ok(self.0.lock().unwrap().last().map_or(Seq(0), |c| c.seq))
        }
    }

    async fn ids(sub: &mut Subscription, n: usize) -> Vec<String> {
        let mut out = Vec::new();
        for _ in 0..n {
            out.push(sub.next().await.unwrap().unwrap().id);
        }
        out
    }

    #[tokio::test]
    async fn live_changes_reach_a_subscriber() {
        let log = MemoryLog::default();
        let bus = Broadcaster::new(16, Seq(0));
        let mut sub = bus.subscribe(&log, Seq(0)).unwrap();
        log.append("a");
        log.append("b");
        assert_eq!(bus.pump(&log).unwrap(), 2);
        assert_eq!(ids(&mut sub, 2).await, ["a", "b"]);
        assert_eq!(sub.last_seq(), Seq(2));
        assert_eq!(bus.pump(&log).unwrap(), 0);
    }

    #[tokio::test]
    async fn resume_replays_the_gap_without_duplicates() {
        let log = MemoryLog::default();
        let bus = Broadcaster::new(16, Seq(0));
        log.append("a");
        log.append("b");
        log.append("c");
        let mut sub = bus.subscribe(&log, Seq(1)).unwrap();
        bus.pump(&log).unwrap();
        log.append("d");
        bus.pump(&log).unwrap();
        assert_eq!(ids(&mut sub, 3).await, ["b", "c", "d"]);
    }

    #[tokio::test]
    async fn a_slow_subscriber_is_told_where_to_resume() {
        let log = MemoryLog::default();
        let bus = Broadcaster::new(2, Seq(0));
        let mut sub = bus.subscribe(&log, Seq(0)).unwrap();
        for id in ["a", "b", "c", "d"] {
            log.append(id);
        }
        bus.pump(&log).unwrap();
        assert_eq!(
            sub.next().await,
            Some(Err(Lagged {
                resume_from: Seq(0)
            }))
        );
        let mut resumed = bus.subscribe(&log, Seq(0)).unwrap();
        assert_eq!(ids(&mut resumed, 4).await, ["a", "b", "c", "d"]);
    }

    #[tokio::test]
    async fn stream_ends_when_the_broadcaster_is_dropped() {
        let log = MemoryLog::default();
        let bus = Broadcaster::new(4, Seq(0));
        let mut sub = bus.subscribe(&log, Seq(0)).unwrap();
        drop(bus);
        assert_eq!(sub.next().await, None);
    }
}
