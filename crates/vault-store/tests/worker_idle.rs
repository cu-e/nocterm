//! Linux scheduler counters for the native worker.
#![cfg(target_os = "linux")]

use futures::executor::block_on;
use nocterm_session::Secret;
use nocterm_vault::VaultStatus;
use nocterm_vault_store::VaultService;
use std::{
    fs,
    io::{self, Write as _},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

#[test]
#[ignore = "manual release benchmark; requires Linux /proc scheduler counters"]
fn measure_idle_vault_worker() {
    let directory = tempfile::tempdir().unwrap();
    let service =
        VaultService::new(directory.path().join("vault"), Duration::from_secs(60)).unwrap();
    let password = || Secret::new("synthetic benchmark master passphrase");
    block_on(service.create(password())).unwrap();
    let worker = vault_thread();
    service.lock();
    assert!(block_on(service.list()).is_err());
    measure_phase(&service, &worker, VaultStatus::Locked);

    block_on(service.unlock(password())).unwrap();
    assert!(block_on(service.list()).unwrap().is_empty());
    measure_phase(&service, &worker, VaultStatus::Unlocked);
}

fn vault_thread() -> PathBuf {
    fs::read_dir("/proc/self/task")
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| {
            fs::read_to_string(path.join("comm")).is_ok_and(|name| name.trim() == "nocterm-vault")
        })
        .expect("vault worker thread")
}

fn measure_phase(service: &VaultService, worker: &Path, status: VaultStatus) {
    // The operation receipts can be sent just before the worker finishes admission.
    thread::sleep(Duration::from_millis(50));
    assert_eq!(service.status(), status);
    let (cpu_before, switches_before) = scheduler_counters(worker);
    let start = Instant::now();
    thread::sleep(Duration::from_secs(2));
    let (cpu, switches) = scheduler_counters(worker);
    assert_eq!(service.status(), status);
    writeln!(
        io::stdout().lock(),
        "status={status:?} elapsed_us={} worker_cpu_ns={} voluntary_switches={}",
        start.elapsed().as_micros(),
        cpu - cpu_before,
        switches - switches_before
    )
    .unwrap();
}

fn scheduler_counters(worker: &Path) -> (u64, u64) {
    let schedstat = fs::read_to_string(worker.join("schedstat")).unwrap();
    let status = fs::read_to_string(worker.join("status")).unwrap();
    let cpu = schedstat
        .split_whitespace()
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let switches = status
        .lines()
        .find_map(|line| line.strip_prefix("voluntary_ctxt_switches:"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    (cpu, switches)
}
