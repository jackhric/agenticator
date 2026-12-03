#![expect(clippy::unwrap_used, reason = "test helpers outside #[test] functions")]

use agt_core::broadcast::Broadcaster;
use agt_core::store::{Change, ChangeLog, ChangeOp, Entity, ProjectRepo, StoreError, TaskRepo};
use agt_domain::kernel::{ErrorKind, Seq};
use agt_domain::work::{Attempt, AttemptState, Task};
use agt_domain::workspace::Project;
use agt_store::SqliteStore;

fn parse<T: TryFrom<String>>(s: &str) -> T
where
    T::Error: std::fmt::Debug,
{
    T::try_from(s.to_owned()).unwrap()
}

fn project(id: &str) -> Project {
    Project {
        id: parse(id),
        name: format!("project {id}"),
        root: parse(&format!("/work/{id}")),
        default_branch: parse("main"),
    }
}

fn task(id: &str, project: &str) -> Task {
    Task {
        id: parse(id),
        project: parse(project),
        title: parse("Add CONTRIBUTING.md"),
        prompt: "Write a short guide.\nKeep it brief.".to_owned(),
        base: parse("main"),
        archived: false,
    }
}

fn attempt(id: &str, task: &str) -> Attempt {
    Attempt {
        id: parse(id),
        task: parse(task),
        provider: parse("fake"),
        worktree: parse(&format!("/work/p1/.agt/worktrees/{id}")),
        branch: parse(&format!("agt/{id}")),
        session: parse(&format!("s-{id}")),
        state: AttemptState::Running,
    }
}

fn seeded() -> SqliteStore {
    let store = SqliteStore::open_in_memory().unwrap();
    store.insert_project(&project("p1")).unwrap();
    store.insert_task(&task("t1", "p1")).unwrap();
    store.insert_attempt(&attempt("a1", "t1")).unwrap();
    store
}

#[test]
fn projects_round_trip() {
    let store = SqliteStore::open_in_memory().unwrap();
    store.insert_project(&project("p1")).unwrap();
    store.insert_project(&project("p2")).unwrap();
    assert_eq!(store.project(&parse("p1")).unwrap(), project("p1"));
    assert_eq!(store.projects().unwrap(), [project("p1"), project("p2")]);
    assert_eq!(
        store.project_by_root(&parse("/work/p2")).unwrap(),
        Some(project("p2"))
    );
    assert_eq!(store.project_by_root(&parse("/elsewhere")).unwrap(), None);
}

#[test]
fn missing_rows_are_not_found() {
    let store = SqliteStore::open_in_memory().unwrap();
    let err = store.project(&parse("nope")).unwrap_err();
    assert_eq!(
        err,
        StoreError::NotFound {
            entity: Entity::Project,
            id: "nope".to_owned()
        }
    );
    assert_eq!(err.kind(), ErrorKind::NotFound);
    assert_eq!(
        store.task(&parse("nope")).unwrap_err().kind(),
        ErrorKind::NotFound
    );
    assert_eq!(
        store.attempt(&parse("nope")).unwrap_err().kind(),
        ErrorKind::NotFound
    );
    assert_eq!(
        store
            .set_task_archived(&parse("nope"), true)
            .unwrap_err()
            .kind(),
        ErrorKind::NotFound
    );
    let err = store
        .transition_attempt(&parse("nope"), AttemptState::Running, AttemptState::Failed)
        .unwrap_err();
    assert_eq!(err.kind(), ErrorKind::NotFound);
}

#[test]
fn duplicates_and_dangling_references_conflict() {
    let store = seeded();
    assert_eq!(
        store.insert_project(&project("p1")).unwrap_err().kind(),
        ErrorKind::Conflict
    );
    let same_root = Project {
        id: parse("p9"),
        ..project("p1")
    };
    assert_eq!(
        store.insert_project(&same_root).unwrap_err().kind(),
        ErrorKind::Conflict
    );
    assert_eq!(
        store
            .insert_task(&task("t2", "missing"))
            .unwrap_err()
            .kind(),
        ErrorKind::Conflict
    );
    assert_eq!(
        store
            .insert_attempt(&attempt("a2", "missing"))
            .unwrap_err()
            .kind(),
        ErrorKind::Conflict
    );
}

#[test]
fn tasks_and_attempts_round_trip_in_insertion_order() {
    let store = seeded();
    store.insert_task(&task("t0", "p1")).unwrap();
    store.insert_attempt(&attempt("a0", "t1")).unwrap();
    assert_eq!(
        store.tasks(&parse("p1")).unwrap(),
        [task("t1", "p1"), task("t0", "p1")]
    );
    assert_eq!(
        store.attempts(&parse("t1")).unwrap(),
        [attempt("a1", "t1"), attempt("a0", "t1")]
    );
    assert_eq!(store.attempts(&parse("t0")).unwrap(), []);

    store.set_task_archived(&parse("t1"), true).unwrap();
    assert!(store.task(&parse("t1")).unwrap().archived);
}

#[test]
fn every_attempt_state_survives_storage() {
    let store = seeded();
    let states = [
        AttemptState::Running,
        AttemptState::Interrupted,
        AttemptState::Validating,
        AttemptState::InReview,
        AttemptState::Merged,
        AttemptState::Failed,
    ];
    for (n, state) in states.into_iter().enumerate() {
        let stored = Attempt {
            state,
            ..attempt(&format!("s{n}"), "t1")
        };
        store.insert_attempt(&stored).unwrap();
        assert_eq!(store.attempt(&stored.id).unwrap(), stored);
    }
}

#[test]
fn transition_is_compare_and_set() {
    let store = seeded();
    let id = parse("a1");
    store
        .transition_attempt(&id, AttemptState::Running, AttemptState::Validating)
        .unwrap();
    assert_eq!(store.attempt(&id).unwrap().state, AttemptState::Validating);

    let err = store
        .transition_attempt(&id, AttemptState::Running, AttemptState::Failed)
        .unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Conflict);
    assert_eq!(store.attempt(&id).unwrap().state, AttemptState::Validating);
}

#[test]
fn triggers_log_every_write_in_order() {
    let store = seeded();
    store.set_task_archived(&parse("t1"), true).unwrap();
    store
        .transition_attempt(
            &parse("a1"),
            AttemptState::Running,
            AttemptState::Validating,
        )
        .unwrap();
    let change = |seq, entity, id: &str, op| Change {
        seq: Seq(seq),
        entity,
        id: id.to_owned(),
        op,
    };
    assert_eq!(
        store.changes_since(Seq(0)).unwrap(),
        [
            change(1, Entity::Project, "p1", ChangeOp::Insert),
            change(2, Entity::Task, "t1", ChangeOp::Insert),
            change(3, Entity::Attempt, "a1", ChangeOp::Insert),
            change(4, Entity::Task, "t1", ChangeOp::Update),
            change(5, Entity::Attempt, "a1", ChangeOp::Update),
        ]
    );
    assert_eq!(store.changes_since(Seq(4)).unwrap().len(), 1);
    assert_eq!(store.last_seq().unwrap(), Seq(5));
}

#[test]
fn failed_writes_log_nothing() {
    let store = seeded();
    let before = store.last_seq().unwrap();
    store.insert_project(&project("p1")).unwrap_err();
    store
        .transition_attempt(&parse("a1"), AttemptState::Merged, AttemptState::Failed)
        .unwrap_err();
    assert_eq!(store.last_seq().unwrap(), before);
}

#[tokio::test]
async fn inserting_a_task_reaches_a_subscriber() {
    let store = SqliteStore::open_in_memory().unwrap();
    store.insert_project(&project("p1")).unwrap();
    let bus = Broadcaster::new(16, store.last_seq().unwrap());
    let mut subscription = bus.subscribe(&store, store.last_seq().unwrap()).unwrap();

    store.insert_task(&task("t1", "p1")).unwrap();
    assert_eq!(bus.pump(&store).unwrap(), 1);

    let change = subscription.next().await.unwrap().unwrap();
    assert_eq!(change.entity, Entity::Task);
    assert_eq!(change.id, "t1");
    assert_eq!(change.op, ChangeOp::Insert);
    assert_eq!(store.task(&parse(&change.id)).unwrap(), task("t1", "p1"));
}

#[tokio::test]
async fn a_reconnecting_subscriber_resumes_from_its_sequence_number() {
    let store = seeded();
    let bus = Broadcaster::new(16, store.last_seq().unwrap());
    let mut subscription = bus.subscribe(&store, Seq(1)).unwrap();
    store.insert_task(&task("t2", "p1")).unwrap();
    bus.pump(&store).unwrap();

    let mut ids = Vec::new();
    for _ in 0..3 {
        ids.push(subscription.next().await.unwrap().unwrap().id);
    }
    assert_eq!(ids, ["t1", "a1", "t2"]);
}

#[test]
fn a_database_file_persists_and_reopens_without_remigrating() {
    let dir = std::env::temp_dir().join(format!("agt-store-it-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("agt.sqlite");
    {
        let store = SqliteStore::open(&path).unwrap();
        store.insert_project(&project("p1")).unwrap();
    }
    let store = SqliteStore::open(&path).unwrap();
    assert_eq!(store.projects().unwrap(), [project("p1")]);
    assert_eq!(store.last_seq().unwrap(), Seq(1));
    drop(store);
    std::fs::remove_dir_all(&dir).unwrap();
}
