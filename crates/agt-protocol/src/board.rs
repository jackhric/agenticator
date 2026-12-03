use agt_domain::work::{Attempt, Column, Task, TaskFacts, column};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(transparent)]
#[ts(type = "number")]
pub struct Seq(pub u64);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Card {
    pub task: Task,
    pub column: Column,
    pub attempts: Vec<Attempt>,
}

impl Card {
    #[must_use]
    pub fn derive(task: Task, attempts: Vec<Attempt>) -> Self {
        let facts = TaskFacts {
            archived: task.archived,
            attempts: attempts.iter().map(|a| a.state).collect(),
        };
        Self {
            column: column(&facts, &[]),
            task,
            attempts,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct BoardSnapshot {
    pub seq: Seq,
    pub cards: Vec<Card>,
}
