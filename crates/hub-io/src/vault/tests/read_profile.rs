use std::{
    hint::black_box,
    io::{Write as _, stdout},
    time::Instant,
};

use super::*;
use crate::store::{Store, VAULT_KIND};
use crate::vault::codec::{KIND, encode};

fn key_binding() -> CredentialBinding {
    CredentialBinding::PrivateKey {
        public_key: "ssh-ed25519 benchmark-key".into(),
    }
}

fn credential_id(index: u128) -> CredentialId {
    CredentialId::from_bytes(index.to_be_bytes())
}

async fn fixture(count: u128, key_text: &str) -> (NativeVault, Arc<MemoryHub>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let (_accounts, slot, record) = signed_in(dir.path());
    let hub = Arc::new(MemoryHub::default());
    hub.set_keyset(Some(record));
    let store = Store::new(hub.clone(), slot.open().unwrap());
    let at = store.ensure(VAULT_KIND).await.unwrap();
    for index in 0..count {
        let (binding, secret) = if index % 4 == 0 {
            (key_binding(), Secret::new(key_text))
        } else {
            (binding(), Secret::new("sample password"))
        };
        let plain = encode(&format!("Credential {index}"), &binding, &secret).unwrap();
        store
            .put(&at, KIND, &credential_id(index).to_string(), &plain, 0)
            .await
            .unwrap();
    }
    (NativeVault::new(slot, hub.clone()), hub, dir)
}

fn report(out: &mut impl std::io::Write, size: u128, operation: &str, mut samples: Vec<Duration>) {
    samples.sort_unstable();
    writeln!(
        out,
        "{size} credentials {operation} n={} p50={:.1?} p95={:.1?}",
        samples.len(),
        samples[samples.len() / 2],
        samples[(samples.len() - 1) * 95 / 100],
    )
    .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "manual encrypted vault read profile"]
async fn measure_hub_vault_credential_reads() {
    let key_text = "synthetic OpenSSH key line +/\\\"\n".repeat(128);
    for (count, iterations) in [(32, 256), (1_024, 128)] {
        let (vault, hub, _dir) = fixture(count, &key_text).await;
        let expected = vault.list().await.unwrap();
        assert_eq!(expected.len() as u128, count);
        assert!(expected.iter().enumerate().all(|(index, row)| {
            row.id == credential_id(index as u128) && row.label == format!("Credential {index}")
        }));
        hub.set_offline(true);
        let mut list = Vec::with_capacity(iterations);
        let mut get = Vec::with_capacity(iterations * 8);
        writeln!(stdout(), "vault profile begin {count}").unwrap();
        for _ in 0..iterations {
            let started = Instant::now();
            let rows = vault.list().await.unwrap();
            list.push(started.elapsed());
            assert_eq!(rows.len(), expected.len());
            for (row, expected) in rows.iter().zip(&expected) {
                assert_eq!(row.id, expected.id);
                assert_eq!(row.label, expected.label);
                assert_eq!(row.binding, expected.binding);
            }
            for _ in 0..8 {
                let started = Instant::now();
                let secret = vault.get(credential_id(0), key_binding()).await.unwrap();
                get.push(started.elapsed());
                assert_eq!(black_box(secret.expose()), key_text);
            }
        }
        let mut out = stdout().lock();
        writeln!(out, "vault profile end {count}").unwrap();
        report(&mut out, count, "list", list);
        report(&mut out, count, "get", get);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "manual Hub worker latency profile with overlapping vault reads"]
async fn measure_hub_latency_during_parallel_vault_reads() {
    const RECORDS: u128 = 4_096;
    const WAVES: usize = 32;
    let key_text = "synthetic OpenSSH key line +/\\\"\n".repeat(128);
    let (vault, hub, _dir) = fixture(RECORDS, &key_text).await;
    let expected = vault.list().await.unwrap();
    assert_eq!(expected.len() as u128, RECORDS);

    for (offline, readers) in [(true, 0), (true, 1), (true, 2), (true, 4), (false, 2)] {
        hub.set_offline(offline);
        let mut lists = Vec::with_capacity(WAVES * readers);
        let mut gets = Vec::with_capacity(WAVES);
        let mut scheduler = Vec::with_capacity(WAVES);
        for _ in 0..WAVES {
            let wave = futures::future::join_all((0..readers).map(|_| {
                let started = Instant::now();
                let result = vault.list();
                async move {
                    let rows = result.await.unwrap();
                    (started.elapsed(), rows)
                }
            }));
            let get = async {
                let started = Instant::now();
                let secret = vault.get(credential_id(1), binding()).await.unwrap();
                gets.push(started.elapsed());
                assert_eq!(secret.expose(), "sample password");
            };
            let ping = async {
                let started = Instant::now();
                tokio::spawn(async {}).await.unwrap();
                scheduler.push(started.elapsed());
            };
            let (answers, (), ()) = tokio::join!(wave, get, ping);
            for (duration, rows) in answers {
                lists.push(duration);
                assert_eq!(rows.len(), expected.len());
                assert!(rows.iter().zip(&expected).all(|(a, b)| {
                    a.id == b.id && a.label == b.label && a.binding == b.binding
                }));
            }
        }
        let mut out = stdout().lock();
        writeln!(out, "parallel vault reads={readers} offline={offline}").unwrap();
        if !lists.is_empty() {
            report(&mut out, RECORDS, "list", lists);
        }
        report(&mut out, RECORDS, "get", gets);
        report(&mut out, RECORDS, "scheduler", scheduler);
    }
}
