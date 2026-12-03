use super::*;
use futures::FutureExt as _;
use nocterm_session::{
    Auth, ConnectRequest, ExecExit, FsError, ProxyConfig, PtySize, RemoteFs, ShellLaunch, Target,
    fs::UploadMode,
    testing::{InMemoryFs, ScriptedTransport},
};
use std::time::Duration;

fn open(exec: &FakeExec, engine: Engine) -> Arc<dyn RemoteFs> {
    let base = ScriptedTransport::default();
    base.queue(
        Some(Arc::new(InMemoryFs::default())),
        Some(Arc::new(exec.clone())),
    );
    let location = ContainerLocation::new(
        HostLocator::Local,
        engine,
        id(),
        RootPath::parse("/workspace vanished").unwrap(),
        ContainerOrigin::Attached,
    )
    .unwrap();
    let session = container_sessions()
        .wrap(Arc::new(base), location)
        .open(ConnectRequest {
            target: Target::new("user", "remote-engine", 22),
            auth: Auth::Auto,
            jumps: vec![],
            term: "xterm".into(),
            size: PtySize::default(),
            proxy: ProxyConfig::default(),
            launch: ShellLaunch::default(),
            connect_timeout: Duration::from_secs(5),
            keepalive_interval: None,
        });
    session.fs().unwrap()
}
fn response(exec: &FakeExec, engine: Engine, bytes: impl Into<Vec<u8>>, status: u32) {
    let sink = exec.queue_stream(format!("{} exec", engine.command().program));
    assert_eq!(sink.send(bytes.into()).now_or_never(), Some(true));
    sink.finish(ExecExit {
        status: Some(status),
        stderr: String::new(),
    });
}
fn ready(exec: &FakeExec, engine: Engine) {
    response(exec, engine, b"nocterm-fs-v1".to_vec(), 0);
}
fn upload_ready(exec: &FakeExec) {
    ready(exec, Engine::Docker);
    response(exec, Engine::Docker, b"1:2\n".to_vec(), 0);
    response(exec, Engine::Docker, b"1:3\x001:4\x00".to_vec(), 0);
}

#[test]
fn container_filesystem_routes_both_engines_and_preserves_nul_delimited_names() {
    for engine in Engine::ALL {
        let exec = FakeExec::default();
        let fs = open(&exec, engine);
        assert!(!fs.capabilities().metadata);
        ready(&exec, engine);
        response(&exec, engine, b"/home/user".to_vec(), 0);
        assert_eq!(block_on(fs.home()).unwrap(), "/home/user");
        assert!(fs.capabilities().metadata);
        response(
            &exec,
            engine,
            b"quote'\n$(literal)\x001:2:81a4:3:644:1:2:5\x00".to_vec(),
            0,
        );
        let entries = block_on(fs.read_dir("/dir ' $(no)\n")).unwrap();
        assert_eq!(entries[0].name, "quote'\n$(literal)");
        assert_eq!(entries[0].size, Some(3));
        for request in exec.requests() {
            assert_eq!(request.program, engine.command().program);
            assert_eq!(
                &request.args[..5],
                &["exec", "--interactive", "--workdir", "/", &id()]
            );
            assert!(!request.args.iter().any(|arg| arg == "--user"));
        }
        let requests = exec.requests();
        let listing = requests.last().unwrap();
        assert_eq!(listing.args.last().unwrap(), "/dir ' $(no)\n");
        assert!(!listing.args[7].contains("/dir ' $(no)"));
    }
}
#[test]
fn invalid_paths_never_execute_and_probe_failures_do_not_advertise_mutations() {
    let exec = FakeExec::default();
    let fs = open(&exec, Engine::Docker);
    for path in [
        "relative",
        "/parent/../file",
        "/parent/./file",
        "/nul\0file",
    ] {
        assert!(block_on(fs.read_dir(path)).is_err());
    }
    assert!(exec.requests().is_empty());
    response(&exec, Engine::Docker, vec![], 76);
    assert!(matches!(block_on(fs.home()), Err(FsError::Unsupported(_))));
    assert!(!fs.capabilities().remove);
    assert!(matches!(block_on(fs.home()), Err(FsError::Unsupported(_))));
    assert_eq!(exec.requests().len(), 1);
}
#[test]
fn typed_metadata_missing_permission_and_malformed_names_are_preserved() {
    let exec = FakeExec::default();
    let fs = open(&exec, Engine::Docker);
    ready(&exec, Engine::Docker);
    response(&exec, Engine::Docker, vec![], 72);
    assert_eq!(block_on(fs.stat("/missing")).unwrap(), None);
    response(&exec, Engine::Docker, vec![], 71);
    assert!(matches!(
        block_on(fs.metadata("/private")),
        Err(FsError::PermissionDenied { .. })
    ));
    response(&exec, Engine::Docker, vec![255, 0], 0);
    assert!(block_on(fs.read_dir("/")).is_err());
}

#[test]
fn container_listings_require_complete_name_metadata_pairs() {
    let exec = FakeExec::default();
    let fs = open(&exec, Engine::Docker);
    ready(&exec, Engine::Docker);
    response(&exec, Engine::Docker, vec![], 0);
    assert!(block_on(fs.read_dir("/directory")).unwrap().is_empty());
    for malformed in [
        &b"entry\0"[..],
        &b"entry\x001:2:81a4:3:644:1:2:5"[..],
        &b"\x001:2:81a4:3:644:1:2:5\0"[..],
        &b"entry\x001:2:81a4:3:644:1:2\0"[..],
        &b"entry\x001:2:81a4:3:644:1:2:5:extra\0"[..],
    ] {
        response(&exec, Engine::Docker, malformed, 0);
        assert!(block_on(fs.read_dir("/directory")).is_err());
    }
    response(&exec, Engine::Docker, b"1:2:81a4:3:644:1:2:".to_vec(), 0);
    let metadata = block_on(fs.metadata("/directory/entry")).unwrap();
    assert_eq!(metadata.size, Some(3));
    assert_eq!(metadata.modified, None);
}

#[test]
#[ignore = "release profile for large container directory listings through RemoteFs"]
fn measure_container_directory_listing() {
    use nocterm_session::EntryKind;
    use std::io::Write as _;
    let count = std::env::var("NOCTERM_PROFILE_DIRECTORY_COUNT")
        .map_or(Ok(4096), |count| count.parse::<usize>())
        .unwrap();
    assert!((1..=100_000).contains(&count));
    let exec = FakeExec::default();
    let filesystem = open(&exec, Engine::Docker);
    ready(&exec, Engine::Docker);
    response(&exec, Engine::Docker, b"/root".to_vec(), 0);
    assert_eq!(block_on(filesystem.home()).unwrap(), "/root");
    let mut payload = Vec::new();
    for index in 0..count {
        write!(&mut payload, "entry-{index:06}\0").unwrap();
        let mode = match index % 3 {
            0 => "81a4",
            1 => "41ed",
            _ => "a1ff",
        };
        write!(&mut payload, "1:2:{mode}:{index}:644:1:2:5\0").unwrap();
    }
    let mut samples = std::array::from_fn::<_, 25, _>(|_| {
        response(&exec, Engine::Docker, payload.clone(), 0);
        let started = std::time::Instant::now();
        let entries = block_on(filesystem.read_dir("/directory")).unwrap();
        let elapsed = started.elapsed();
        assert_eq!(entries.len(), count);
        for (index, entry) in entries.iter().enumerate() {
            assert_eq!(entry.name, format!("entry-{index:06}"));
            assert_eq!(entry.size, Some(index as u64));
            assert_eq!(entry.is_symlink, index % 3 == 2);
            assert_eq!(
                entry.kind,
                match index % 3 {
                    0 => EntryKind::File,
                    1 => EntryKind::Directory,
                    _ => EntryKind::Other,
                }
            );
        }
        elapsed
    });
    samples.sort_unstable();
    writeln!(
        std::io::stdout().lock(),
        "entries={count} listing_p50={:?} listing_max={:?}",
        samples[12],
        samples[24]
    )
    .unwrap();
}
#[test]
fn upload_collision_seals_writes_and_allows_same_parent_publication_retry() {
    let exec = FakeExec::default();
    let fs = open(&exec, Engine::Docker);
    upload_ready(&exec);
    let mut upload = block_on(fs.upload("/parent/file", UploadMode::Create)).unwrap();
    response(&exec, Engine::Docker, b"3".to_vec(), 0);
    block_on(upload.write(vec![0, 1, 255])).unwrap();
    response(&exec, Engine::Docker, vec![], 73);
    assert!(matches!(
        block_on(upload.publish_as("collision".into())),
        Err(FsError::AlreadyExists { .. })
    ));
    assert!(block_on(upload.write(vec![2])).is_err());
    response(&exec, Engine::Docker, b"published".to_vec(), 0);
    assert_eq!(
        block_on(upload.publish_as("new name".into())).unwrap(),
        "/parent/new name"
    );
    let requests = exec.requests();
    assert_eq!(requests[3].stdin, Some(vec![0, 1, 255]));
    assert_eq!(requests[3].args.last().unwrap(), "3");
    assert!(requests[4].args.iter().any(|arg| arg == "collision"));
    assert!(requests[5].args.iter().any(|arg| arg == "new name"));
}
#[test]
fn oversized_chunks_poison_publication_and_drop_cleans_only_recorded_stage() {
    let exec = FakeExec::default();
    let fs = open(&exec, Engine::Docker);
    upload_ready(&exec);
    let mut upload = block_on(fs.upload("/parent/file", UploadMode::Replace)).unwrap();
    assert!(block_on(upload.write(vec![0; 32769])).is_err());
    assert!(block_on(upload.publish_as("new".into())).is_err());
    response(&exec, Engine::Docker, vec![], 0);
    response(&exec, Engine::Docker, b"/root".to_vec(), 0);
    drop(upload);
    block_on(fs.home()).unwrap();
    let requests = exec.requests();
    assert_eq!(requests.len(), 5);
    let cleanup = &requests[3];
    assert!(cleanup.args.iter().any(|arg| arg == "1:3"));
    assert!(cleanup.args.iter().any(|arg| arg == "1:4"));
    assert!(cleanup.args[7].contains("rmdir"));
}
#[test]
fn changed_parent_or_stage_refuses_append_and_cannot_publish() {
    let exec = FakeExec::default();
    let fs = open(&exec, Engine::Docker);
    upload_ready(&exec);
    let mut upload = block_on(fs.upload("/parent/file", UploadMode::Create)).unwrap();
    response(&exec, Engine::Docker, vec![], 75);
    assert!(block_on(upload.write(vec![7])).is_err());
    let count = exec.requests().len();
    assert!(block_on(upload.publish_as("other".into())).is_err());
    assert_eq!(exec.requests().len(), count);
    response(&exec, Engine::Docker, vec![], 75);
    assert!(block_on(upload.cancel()).is_err());
}
#[test]
fn download_streams_beyond_exec_backlog_and_respects_requested_read_size() {
    let exec = FakeExec::default();
    let fs = open(&exec, Engine::Docker);
    ready(&exec, Engine::Docker);
    let sink = exec.queue_stream("docker exec");
    let data: Vec<_> = (0..1024 * 1024 + 33)
        .map(|index| (index % 251) as u8)
        .collect();
    let expected = data.clone();
    let producer = std::thread::spawn(move || {
        block_on(async move {
            assert!(sink.send(format!("{}\0", data.len()).into_bytes()).await);
            for chunk in data.chunks(8192) {
                assert!(sink.send(chunk.to_vec()).await);
            }
            sink.finish(ExecExit {
                status: Some(0),
                stderr: String::new(),
            });
        })
    });
    let mut download = block_on(fs.download("/large")).unwrap();
    let mut actual = Vec::new();
    loop {
        let chunk = block_on(download.read(777)).unwrap();
        assert!(chunk.len() <= 777);
        if chunk.is_empty() {
            break;
        }
        actual.extend(chunk);
    }
    block_on(download.close()).unwrap();
    producer.join().unwrap();
    assert_eq!(actual, expected);
}
#[test]
fn download_refuses_special_files_and_detects_truncation() {
    let exec = FakeExec::default();
    let fs = open(&exec, Engine::Docker);
    ready(&exec, Engine::Docker);
    response(&exec, Engine::Docker, vec![], 76);
    assert!(matches!(
        block_on(fs.download("/pipe")),
        Err(FsError::Unsupported(_))
    ));
    response(&exec, Engine::Docker, b"5\0ab".to_vec(), 0);
    let mut download = block_on(fs.download("/truncated")).unwrap();
    assert_eq!(block_on(download.read(8)).unwrap(), b"ab");
    assert!(block_on(download.read(8)).is_err());
}

#[test]
fn download_preserves_first_byte_across_admission_and_chunk_boundaries() {
    let exec = FakeExec::default();
    let fs = open(&exec, Engine::Docker);
    ready(&exec, Engine::Docker);
    for (chunks, expected) in [
        (vec![&b"0\0"[..]], &b""[..]),
        (vec![&b"1\0"[..], &b"x"[..]], &b"x"[..]),
        (
            vec![&b"1"[..], &b"2\0abc"[..], &b"defghijkl"[..]],
            &b"abcdefghijkl"[..],
        ),
        (vec![&b"5\0abcde"[..]], &b"abcde"[..]),
    ] {
        let sink = exec.queue_stream("docker exec");
        for chunk in chunks {
            assert_eq!(sink.send(chunk.to_vec()).now_or_never(), Some(true));
        }
        sink.finish(ExecExit {
            status: Some(0),
            stderr: String::new(),
        });
        drop(sink);
        let mut download = block_on(fs.download("/file")).unwrap();
        let mut actual = Vec::new();
        for max in [1, 3, 2, 32768].into_iter().cycle() {
            let bytes = block_on(download.read(max)).unwrap();
            assert!(bytes.len() <= max);
            if bytes.is_empty() {
                break;
            }
            actual.extend(bytes);
        }
        assert_eq!(actual, expected);
        assert!(block_on(download.read(1)).unwrap().is_empty());
        block_on(download.close()).unwrap();
    }
}

async fn observed(exec: &FakeExec, count: usize) {
    for _ in 0..1000 {
        if exec.requests().len() >= count {
            return;
        }
        async_io::Timer::after(Duration::from_millis(1)).await;
    }
    panic!("filesystem command was not observed");
}
#[test]
fn abandoned_append_acknowledgement_prevents_publication_and_releases_process() {
    block_on(async {
        let exec = FakeExec::default();
        let fs = open(&exec, Engine::Docker);
        upload_ready(&exec);
        let mut upload = fs.upload("/parent/file", UploadMode::Create).await.unwrap();
        let sink = exec.queue_stream("docker exec");
        let write = upload.write(vec![1]);
        let observed = observed(&exec, 4);
        futures::pin_mut!(observed);
        match futures::future::select(write, observed).await {
            futures::future::Either::Right(((), pending)) => drop(pending),
            _ => panic!("write unexpectedly acknowledged"),
        }
        assert!(upload.publish_as("other".into()).await.is_err());
        assert_eq!(exec.requests().len(), 4);
        assert!(sink.is_closed());
        response(&exec, Engine::Docker, vec![], 0);
        upload.cancel().await.unwrap();
    });
}
#[test]
fn abandoned_download_read_cancels_held_output_without_starving_other_operations() {
    block_on(async {
        let exec = FakeExec::default();
        let fs = open(&exec, Engine::Docker);
        ready(&exec, Engine::Docker);
        let sink = exec.queue_stream("docker exec");
        assert!(sink.send(b"2\0a".to_vec()).await);
        let mut download = fs.download("/held").await.unwrap();
        assert_eq!(download.read(1).await.unwrap(), b"a");
        let read = download.read(1);
        let pending = async_io::Timer::after(Duration::from_millis(20));
        futures::pin_mut!(pending);
        match futures::future::select(read, pending).await {
            futures::future::Either::Right((_, pending)) => drop(pending),
            _ => panic!("read unexpectedly completed"),
        }
        response(&exec, Engine::Docker, b"/root".to_vec(), 0);
        assert_eq!(fs.home().await.unwrap(), "/root");
        assert!(sink.is_closed());
        download.close().await.unwrap();
    });
}

#[test]
fn container_sessions_preserve_the_original_native_connection_source() {
    use nocterm_session::{ConnectionOpenOptions, testing::ScriptedConnectionSource};
    let revoker = ScriptedConnectionSource::default();
    let source = revoker.source();
    let base = ScriptedTransport::default();
    let driver = base.queue_with_source(None, None, source.clone());
    let location = ContainerLocation::new(
        HostLocator::Local,
        Engine::Docker,
        id(),
        RootPath::parse("/workspace").unwrap(),
        ContainerOrigin::Attached,
    )
    .unwrap();
    let transport = container_sessions().wrap(Arc::new(base.clone()), location);
    let request = ConnectRequest {
        target: Target::new("user", "remote-engine", 22),
        auth: Auth::Auto,
        jumps: Vec::new(),
        term: "xterm".into(),
        size: Default::default(),
        proxy: Default::default(),
        launch: Default::default(),
        connect_timeout: Duration::from_secs(5),
        keepalive_interval: None,
    };
    let session = transport.open_with(request, ConnectionOpenOptions::new(source));
    assert_eq!(base.requests().len(), 1);
    assert!(session.input("original account"));
    assert!(matches!(
        block_on(driver.next_command()),
        Some(nocterm_session::Command::Input(_))
    ));
    revoker.revoke();
    assert!(!session.input("replacement account"));
}

#[test]
fn an_upload_batch_uses_one_acknowledged_container_command() {
    let exec = FakeExec::default();
    let fs = open(&exec, Engine::Docker);
    upload_ready(&exec);
    let mut upload = block_on(fs.upload("/parent/file", UploadMode::Create)).unwrap();
    let chunks = vec![vec![7; 32768]; 8];
    response(&exec, Engine::Docker, b"262144".to_vec(), 0);
    block_on(upload.write_batch(chunks)).unwrap();
    let requests = exec.requests();
    assert_eq!(requests.len(), 4, "probe, parent, stage, one batch");
    assert_eq!(requests[3].stdin.as_ref().unwrap().len(), 262144);
    response(&exec, Engine::Docker, vec![], 0);
    block_on(upload.cancel()).unwrap();
}

#[test]
#[ignore = "release profile of container download through RemoteFs"]
fn measure_container_download() {
    use std::{io::Write as _, time::Instant};
    let read_size = std::env::var("NOCTERM_PROFILE_READ_SIZE")
        .map_or(Ok(32768), |size| size.parse::<usize>())
        .unwrap();
    let output_size = std::env::var("NOCTERM_PROFILE_OUTPUT_SIZE")
        .map_or(Ok(32768), |size| size.parse::<usize>())
        .unwrap();
    assert!((1..=32768).contains(&read_size));
    assert!((1..=256 * 1024).contains(&output_size));
    let data: Vec<_> = (0..8 * 1024 * 1024 + 33)
        .map(|index| (index % 251) as u8)
        .collect();
    let exec = FakeExec::default();
    let fs = open(&exec, Engine::Docker);
    ready(&exec, Engine::Docker);
    response(&exec, Engine::Docker, b"/root".to_vec(), 0);
    assert_eq!(block_on(fs.home()).unwrap(), "/root");
    let mut samples = Vec::new();
    let mut reads = 0usize;
    for _ in 0..7 {
        let sink = exec.queue_stream("docker exec");
        let started = Instant::now();
        std::thread::scope(|scope| {
            let source = &data;
            let producer = scope.spawn(move || {
                block_on(async {
                    assert!(sink.send(format!("{}\0", source.len()).into_bytes()).await);
                    for chunk in source.chunks(output_size) {
                        assert!(sink.send(chunk.to_vec()).await);
                    }
                    sink.finish(ExecExit {
                        status: Some(0),
                        stderr: String::new(),
                    });
                });
            });
            let mut download = block_on(fs.download("/large")).unwrap();
            let mut actual = Vec::with_capacity(data.len());
            loop {
                let chunk = block_on(download.read(read_size)).unwrap();
                assert!(chunk.len() <= read_size);
                if chunk.is_empty() {
                    break;
                }
                reads += 1;
                actual.extend(chunk);
            }
            block_on(download.close()).unwrap();
            producer.join().unwrap();
            samples.push(started.elapsed());
            assert_eq!(actual, data);
        });
    }
    samples.sort_unstable();
    writeln!(std::io::stdout().lock(),
        "output_size={output_size} read_size={read_size} reads={reads} transfer_p50={:?} transfer_max={:?}",
        samples[3], samples[6]).unwrap();
}
