use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};

use agt_core::process::{Child, CommandSpec, Exit, Output, ProcessError, ProcessSpawner};
use tokio::sync::{mpsc, oneshot};

/// The test's end of a fake child process.
#[derive(Debug)]
pub struct ChildEnd {
    pub stdin: mpsc::Receiver<String>,
    pub stdout: mpsc::Sender<String>,
    pub exit: oneshot::Sender<Exit>,
}

#[must_use]
pub fn fake_child() -> (Child, ChildEnd) {
    let (stdin_tx, stdin_rx) = mpsc::channel(256);
    let (stdout_tx, stdout_rx) = mpsc::channel(256);
    let (exit_tx, exit_rx) = oneshot::channel();
    let child = Child {
        stdin: stdin_tx,
        stdout: stdout_rx,
        exit: exit_rx,
    };
    let end = ChildEnd {
        stdin: stdin_rx,
        stdout: stdout_tx,
        exit: exit_tx,
    };
    (child, end)
}

/// Hands out queued fake children and canned `run` outputs, and records every spec.
#[derive(Debug, Default)]
pub struct QueueSpawner {
    children: Mutex<VecDeque<Child>>,
    outputs: Mutex<VecDeque<Output>>,
    specs: Mutex<Vec<CommandSpec>>,
}

impl QueueSpawner {
    pub fn push_child(&self) -> ChildEnd {
        let (child, end) = fake_child();
        self.children
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(child);
        end
    }

    pub fn push_output(&self, code: i32, stdout: &str) {
        self.outputs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(Output {
                code: Some(code),
                stdout: stdout.as_bytes().to_vec(),
                stderr: Vec::new(),
            });
    }

    pub fn specs(&self) -> Vec<CommandSpec> {
        self.specs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn record(&self, spec: CommandSpec) -> String {
        let program = spec.program.clone();
        self.specs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(spec);
        program
    }
}

impl ProcessSpawner for QueueSpawner {
    fn run(&self, spec: CommandSpec) -> impl Future<Output = Result<Output, ProcessError>> + Send {
        let program = self.record(spec);
        let output = self
            .outputs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
            .ok_or(ProcessError::NotFound { program });
        std::future::ready(output)
    }

    fn spawn(&self, spec: CommandSpec) -> Result<Child, ProcessError> {
        let program = self.record(spec);
        self.children
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
            .ok_or(ProcessError::NotFound { program })
    }
}
