//! A plugin terminal's files: what the plugin is asked and how its answers become a file system.

use std::sync::{Arc, Mutex};

use futures::{StreamExt as _, channel::mpsc, executor::block_on, future::join};
use nocterm_plugin_api::{
    base64,
    capability::files::{
        FileAnswer, FileEntry, FileFailure, FileOp, MAX_FILE_BYTES, MAX_FILE_REQUESTS,
    },
};
use nocterm_session::{EntryKind, FsError, RemoteFs, fs::UploadMode};

use super::PluginFs;

/// A plugin that answers each request with the next of `answers`, and the requests it was asked.
fn plugin(
    answers: Vec<FileAnswer>,
) -> (
    PluginFs,
    impl std::future::Future<Output = ()>,
    Arc<Mutex<Vec<FileOp>>>,
) {
    let (fs, mut asked) = PluginFs::channel();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let serve = async move {
        let mut answers = answers.into_iter();
        while let Some(request) = asked.next().await {
            let (op, reply) = request.into_parts();
            log.lock().unwrap().push(op);
            match answers.next() {
                Some(answer) => {
                    let _ = reply.send(answer);
                }
                None => break,
            }
        }
    };
    (fs, serve, seen)
}

fn file(name: &str, directory: bool) -> FileEntry {
    FileEntry {
        name: name.into(),
        directory,
        size: (!directory).then_some(12),
        modified: Some(1_700_000_000),
    }
}

#[test]
fn a_listing_becomes_entries_and_a_failure_its_error() {
    let (fs, serve, seen) = plugin(vec![
        FileAnswer::Listed(vec![
            file("plugins", true),
            file("server.properties", false),
        ]),
        FileAnswer::Failed(FileFailure::NotFound),
    ]);
    let (listed, missing) = block_on(join(
        async {
            let listed = fs.read_dir("/").await;
            let missing = fs.read_dir("/gone").await;
            drop(fs);
            (listed, missing)
        },
        serve,
    ))
    .0;
    let listed = listed.unwrap();
    assert_eq!(listed[0].kind, EntryKind::Directory);
    assert_eq!(
        (listed[1].name.as_str(), listed[1].size),
        ("server.properties", Some(12))
    );
    assert!(matches!(missing, Err(FsError::NotFound { path }) if path == "/gone"));
    assert_eq!(
        seen.lock().unwrap().as_slice(),
        [
            FileOp::List { path: "/".into() },
            FileOp::List {
                path: "/gone".into()
            }
        ]
    );
}

#[test]
fn a_path_with_parent_steps_is_refused_without_asking_the_plugin() {
    let (fs, serve, seen) = plugin(vec![FileAnswer::Done]);
    let refused = block_on(join(
        async {
            let refused = fs.remove_file("/a/../etc/passwd").await;
            drop(fs);
            refused
        },
        serve,
    ))
    .0;
    assert!(matches!(refused, Err(FsError::Other(_))));
    assert!(seen.lock().unwrap().is_empty());
}

#[test]
fn a_download_hands_out_the_bytes_in_the_chunks_asked() {
    let bytes: Vec<u8> = (0..=255).collect();
    let (fs, serve, _) = plugin(vec![FileAnswer::Content(base64::encode(&bytes))]);
    let chunks = block_on(join(
        async {
            let mut download = fs.download("/world/level.dat").await.unwrap();
            let mut chunks = Vec::new();
            loop {
                let chunk = download.read(100).await.unwrap();
                if chunk.is_empty() {
                    break;
                }
                chunks.push(chunk);
            }
            drop(fs);
            chunks
        },
        serve,
    ))
    .0;
    assert_eq!(
        chunks.iter().map(Vec::len).collect::<Vec<_>>(),
        [100, 100, 56]
    );
    assert_eq!(chunks.concat(), bytes, "binary bytes come back whole");
}

#[test]
fn an_upload_is_written_whole_when_finished_and_a_new_name_lands_beside_it() {
    let (fs, serve, seen) = plugin(vec![FileAnswer::Done, FileAnswer::Done]);
    let published = block_on(join(
        async {
            let mut upload = fs
                .upload("/plugins/a.yml", UploadMode::Create)
                .await
                .unwrap();
            upload.write(b"motd=".to_vec()).await.unwrap();
            upload.write(vec![0xff, 0x00]).await.unwrap();
            let first = upload.finish().await.unwrap();
            let mut renamed = fs
                .upload("/plugins/a.yml", UploadMode::Replace)
                .await
                .unwrap();
            renamed.write(b"x".to_vec()).await.unwrap();
            let second = renamed.publish_as("b.yml".into()).await.unwrap();
            drop(fs);
            (first, second)
        },
        serve,
    ))
    .0;
    assert_eq!(
        published,
        ("/plugins/a.yml".into(), "/plugins/b.yml".into())
    );
    let seen = seen.lock().unwrap();
    assert_eq!(
        seen[0],
        FileOp::Write {
            path: "/plugins/a.yml".into(),
            data: base64::encode(b"motd=\xff\x00"),
            create: true,
        }
    );
    assert!(
        matches!(&seen[1], FileOp::Write { path, create: false, .. } if path == "/plugins/b.yml")
    );
}

#[test]
fn an_upload_larger_than_a_plugin_file_is_refused_before_the_plugin_is_asked() {
    let (fs, serve, seen) = plugin(vec![FileAnswer::Done]);
    let refused = block_on(join(
        async {
            let mut upload = fs.upload("/big.bin", UploadMode::Create).await.unwrap();
            let refused = upload.write(vec![0; MAX_FILE_BYTES + 1]).await;
            drop(upload);
            drop(fs);
            refused
        },
        serve,
    ))
    .0;
    assert!(refused.is_err());
    assert!(seen.lock().unwrap().is_empty());
}

#[test]
fn rejected_batches_leave_prior_bytes_available_for_a_valid_batch() {
    let (fs, serve, seen) = plugin(vec![FileAnswer::Done]);
    block_on(join(
        async move {
            let mut upload = fs.upload("/batch.bin", UploadMode::Create).await.unwrap();
            upload.write(vec![1; 32 * 1024]).await.unwrap();
            assert!(upload.write_batch(vec![vec![2]; 9]).await.is_err());
            assert!(
                upload
                    .write_batch(vec![vec![2; 32 * 1024 + 1]])
                    .await
                    .is_err()
            );
            assert!(
                upload
                    .write_batch(vec![vec![2; 32 * 1024]; 5])
                    .await
                    .is_err()
            );
            upload
                .write_batch(vec![vec![3; 32 * 1024]; 4])
                .await
                .unwrap();
            assert_eq!(upload.finish().await.unwrap(), "/batch.bin");
        },
        serve,
    ));
    let seen = seen.lock().unwrap();
    let [
        FileOp::Write {
            path,
            data,
            create: true,
        },
    ] = seen.as_slice()
    else {
        panic!("one staged write expected");
    };
    assert_eq!(path, "/batch.bin");
    let bytes = base64::decode(data).unwrap();
    assert_eq!(bytes.len(), MAX_FILE_BYTES);
    assert_eq!(&bytes[..32 * 1024], vec![1; 32 * 1024]);
    assert_eq!(&bytes[32 * 1024..], vec![3; 128 * 1024]);
}

#[test]
fn a_second_batch_and_a_single_chunk_extend_the_same_file_in_order() {
    let (fs, serve, seen) = plugin(vec![FileAnswer::Done]);
    block_on(join(
        async move {
            let mut upload = fs.upload("/continued", UploadMode::Create).await.unwrap();
            upload
                .write_batch(vec![b"ab".to_vec(), b"c".to_vec()])
                .await
                .unwrap();
            upload
                .write_batch(vec![b"d".to_vec(), b"efg".to_vec()])
                .await
                .unwrap();
            upload.write(b"hij".to_vec()).await.unwrap();
            assert_eq!(upload.finish().await.unwrap(), "/continued");
        },
        serve,
    ));
    assert_eq!(
        seen.lock().unwrap().as_slice(),
        [FileOp::Write {
            path: "/continued".into(),
            data: base64::encode(b"abcdefghij"),
            create: true,
        }],
    );
}

#[test]
fn finishing_an_empty_file_and_reading_it_back_preserve_eof() {
    let (fs, serve, seen) = plugin(vec![FileAnswer::Done, FileAnswer::Content(String::new())]);
    block_on(join(
        async move {
            let upload = fs.upload("/empty", UploadMode::Create).await.unwrap();
            assert_eq!(upload.finish().await.unwrap(), "/empty");
            let mut read = fs.download("/empty").await.unwrap();
            assert!(read.read(MAX_FILE_BYTES).await.unwrap().is_empty());
            assert!(read.read(1).await.unwrap().is_empty());
            read.close().await.unwrap();
        },
        serve,
    ));
    assert!(matches!(
        seen.lock().unwrap().as_slice(),
        [FileOp::Write { path, data, create: true }, FileOp::Read { path: read }]
            if path == "/empty" && data.is_empty() && read == "/empty"
    ));
}

#[test]
fn an_unpolled_publication_cannot_outlive_a_canceled_upload() {
    use futures::FutureExt as _;

    let (fs, mut asked) = PluginFs::channel();
    block_on(async {
        let mut upload = fs.upload("/file", UploadMode::Create).await.unwrap();
        upload.write(vec![7]).await.unwrap();
        let publication = upload.publish_as("file".into());
        upload.cancel().await.unwrap();
        assert!(matches!(publication.now_or_never(), Some(Err(_))));
    });
    assert!(asked.try_recv().is_err());
}

#[test]
fn an_unacknowledged_publication_keeps_the_stage_sealed() {
    use futures::FutureExt as _;

    let (fs, mut asked) = PluginFs::channel();
    block_on(async {
        let mut upload = fs.upload("/file", UploadMode::Create).await.unwrap();
        upload.write(vec![7]).await.unwrap();
        let mut publication = upload.publish_as("file".into());
        assert!(publication.as_mut().now_or_never().is_none());
        let (_, reply) = asked.try_recv().unwrap().into_parts();
        assert!(upload.publish_as("overlap".into()).await.is_err());
        drop(publication);
        assert!(reply.is_canceled());
        assert!(upload.write(vec![8]).await.is_err());
        assert!(upload.publish_as("unknown".into()).await.is_err());
        assert!(upload.finish().await.is_err());
    });
    assert!(asked.try_recv().is_err());
}

#[test]
fn a_replace_collision_cannot_publish_the_stage_under_another_name() {
    let (fs, serve, seen) = plugin(vec![FileAnswer::Failed(FileFailure::AlreadyExists)]);
    block_on(join(
        async move {
            let mut upload = fs.upload("/original", UploadMode::Replace).await.unwrap();
            upload.write(vec![7]).await.unwrap();
            assert!(matches!(
                upload.publish_as("original".into()).await,
                Err(FsError::AlreadyExists { path }) if path == "/original"
            ));
            assert!(upload.publish_as("retry".into()).await.is_err());
        },
        serve,
    ));
    assert!(matches!(
        seen.lock().unwrap().as_slice(),
        [FileOp::Write { path, create: false, .. }] if path == "/original"
    ));
}

#[tokio::test]
async fn a_full_size_transfer_publishes_the_same_bytes_after_a_late_name_collision() {
    use nocterm_localfs::LocalFilesystem;
    use nocterm_session::{HostAddress, Target};
    use nocterm_transfer_runtime::{TransferRuntime, TransferRuntimeDeps};
    use nocterm_transfers::{
        CollisionPolicy, TransferRequests, TransferService, TransferState, UploadRequest,
    };
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let source = root.join("source.bin");
    let bytes: Vec<_> = (0..5).flat_map(|chunk| vec![chunk; 32 * 1024]).collect();
    std::fs::write(&source, &bytes).unwrap();
    let local = Arc::new(LocalFilesystem::with_base(root).unwrap());
    let transfers =
        TransferRuntime::start(TransferRuntimeDeps::new(local, Default::default())).unwrap();
    let (fs, serve, seen) = plugin(vec![
        FileAnswer::Found(None),
        FileAnswer::Failed(FileFailure::AlreadyExists),
        FileAnswer::Found(None),
        FileAnswer::Done,
    ]);
    let id = transfers
        .enqueue(UploadRequest {
            sources: vec![source],
            host: HostAddress::direct(Target::new("probe", "plugin", 22)),
            destination: "/dest".into(),
            fs: Arc::new(fs),
            collisions: CollisionPolicy::Rename,
        })
        .unwrap();
    let finished = async {
        loop {
            let revision = transfers.revision().unwrap();
            let progress = transfers.progress(id).unwrap();
            if progress.state.finished() {
                break progress;
            }
            transfers.changed_since(revision).unwrap().await;
        }
    };
    let progress = tokio::select! {
        result = tokio::time::timeout(Duration::from_secs(10), finished) => result.unwrap(),
        () = serve => panic!("the plugin stopped serving the transfer"),
    };
    assert_eq!(progress.state, TransferState::Completed, "{progress:?}");
    assert_eq!(progress.sent_bytes, MAX_FILE_BYTES as u64);
    let seen = seen.lock().unwrap();
    let writes: Vec<_> = seen
        .iter()
        .filter(|op| matches!(op, FileOp::Write { .. }))
        .collect();
    let data = base64::encode(&bytes);
    assert_eq!(
        writes,
        [
            &FileOp::Write {
                path: "/dest/source.bin".into(),
                data: data.clone(),
                create: true
            },
            &FileOp::Write {
                path: "/dest/source (1).bin".into(),
                data,
                create: true
            },
        ]
    );
}

#[test]
#[ignore = "manual timing for bounded plugin file staging"]
fn measure_plugin_file_staging() {
    use std::{hint::black_box, io::Write as _, time::Instant};

    let (fs, mut asked) = PluginFs::channel();
    block_on(async {
        for count in [1, 5] {
            let mut stage = Vec::new();
            let mut abandoned = Vec::new();
            for _ in 0..250 {
                let mut upload = fs.upload("/timed", UploadMode::Create).await.unwrap();
                let input = (0..count).map(|id| vec![id; 32 * 1024]).collect();
                let start = Instant::now();
                upload.write_batch(black_box(input)).await.unwrap();
                stage.push(start.elapsed().as_nanos());
                let start = Instant::now();
                let publication = black_box(upload.finish());
                abandoned.push(start.elapsed().as_nanos());
                drop(publication);
            }
            stage.sort_unstable();
            abandoned.sort_unstable();
            writeln!(
                std::io::stdout().lock(),
                "{count} chunks of 32 KiB, staging median/p95 {}/{} ns, unpolled finish median/p95 {}/{} ns",
                stage[125], stage[237], abandoned[125], abandoned[237],
            ).unwrap();
        }
    });
    assert!(asked.try_recv().is_err());
}

#[test]
fn creating_a_directory_that_is_there_already_is_accepted() {
    let (fs, serve, _) = plugin(vec![
        FileAnswer::Failed(FileFailure::AlreadyExists),
        FileAnswer::Found(Some(file("plugins", true))),
        FileAnswer::Failed(FileFailure::AlreadyExists),
        FileAnswer::Found(Some(file("plugins", false))),
    ]);
    let (directory, plain_file) = block_on(join(
        async {
            let directory = fs.create_dir("/plugins").await;
            let plain_file = fs.create_dir("/plugins").await;
            drop(fs);
            (directory, plain_file)
        },
        serve,
    ))
    .0;
    assert!(directory.is_ok());
    assert!(matches!(plain_file, Err(FsError::AlreadyExists { .. })));
}

#[test]
fn a_plugin_that_never_answers_fails_the_request() {
    let (fs, serve, _) = plugin(Vec::new());
    let failed = block_on(join(
        async {
            let failed = fs.stat("/").await;
            drop(fs);
            failed
        },
        serve,
    ))
    .0;
    assert!(matches!(failed, Err(FsError::Other(_))));
}

#[test]
fn canceling_asks_cannot_leave_an_unbounded_mailbox() {
    use futures::FutureExt as _;

    let (fs, mut asked) = PluginFs::channel();
    for _ in 0..512 {
        let _ = fs.read_dir("/").now_or_never();
    }
    for _ in 0..MAX_FILE_REQUESTS {
        let (_, reply) = asked.try_recv().unwrap().into_parts();
        assert!(reply.is_canceled());
    }
    assert!(matches!(asked.try_recv(), Err(mpsc::TryRecvError::Empty)));

    let mut followup = fs.read_dir("/next");
    assert!(followup.as_mut().now_or_never().is_none());
    let (op, reply) = asked.try_recv().unwrap().into_parts();
    assert!(matches!(op, FileOp::List { path } if path == "/next"));
    reply.send(FileAnswer::Listed(Vec::new())).unwrap();
    assert!(matches!(followup.as_mut().now_or_never(), Some(Ok(list)) if list.is_empty()));
}

#[test]
fn dispatched_requests_still_use_slots_until_answered_or_canceled() {
    use futures::FutureExt as _;

    let (fs, mut asked) = PluginFs::channel();
    let mut requests = Vec::new();
    for _ in 0..MAX_FILE_REQUESTS {
        let mut future = fs.read_dir("/");
        assert!(future.as_mut().now_or_never().is_none());
        let (_, reply) = asked.try_recv().unwrap().into_parts();
        requests.push((future, reply));
    }
    assert!(matches!(
        fs.read_dir("/refused").now_or_never(),
        Some(Err(FsError::Other(_)))
    ));
    assert!(matches!(asked.try_recv(), Err(mpsc::TryRecvError::Empty)));

    let (canceled, reply) = requests.pop().unwrap();
    drop(canceled);
    assert!(reply.is_canceled());
    let mut next = fs.read_dir("/accepted");
    assert!(next.as_mut().now_or_never().is_none());
    let (_, reply) = asked.try_recv().unwrap().into_parts();
    reply.send(FileAnswer::Listed(Vec::new())).unwrap();
    assert!(matches!(next.as_mut().now_or_never(), Some(Ok(list)) if list.is_empty()));
}
