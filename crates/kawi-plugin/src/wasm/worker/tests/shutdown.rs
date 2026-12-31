use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::*;
use crate::wasm::bridge::OperationWakes;
use crate::wasm::cancellation::Cancellation;
use crate::wasm::state::pending_calls;
use crate::wasm::wait::InvocationWait;

#[test]
fn shutdown_drains_a_full_command_queue_without_blocking() {
    let (commands, receiver) = mpsc::sync_channel(1);
    commands.try_send(WasmCommand::Activate).unwrap();
    let cancellation = Cancellation::new();
    cancellation.request_shutdown();
    assert!(matches!(
        next_command(&receiver, &cancellation),
        Some(WasmCommand::Activate)
    ));
    assert!(next_command(&receiver, &cancellation).is_none());
}

#[test]
fn shutdown_does_not_block_on_a_full_command_queue() {
    let (commands, receiver) = mpsc::sync_channel(1);
    commands.try_send(WasmCommand::Activate).unwrap();
    let handle = WasmWorkerHandle {
        commands,
        status: Arc::new(Mutex::new(PluginStatus::Stopped)),
        event_filter: Arc::new(Mutex::new(BTreeSet::new())),
        pending: pending_calls(),
        cancellation: Cancellation::new(),
        requirements: Arc::new(BTreeMap::new()),
        operation_wakes: OperationWakes::default(),
        wait: InvocationWait::default(),
    };
    let (done_tx, done_rx) = mpsc::channel();
    let shutdown = std::thread::spawn(move || {
        handle.shutdown();
        done_tx.send(()).unwrap();
    });
    done_rx
        .recv_timeout(Duration::from_secs(1))
        .expect("shutdown blocked on a full command queue");
    drop(receiver);
    shutdown.join().unwrap();
}
