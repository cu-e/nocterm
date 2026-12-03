use super::*;

#[test]
fn hostile_directory_listing_is_bounded_and_names_cannot_escape_parent() {
    let mut budget = ListingBudget::default();
    assert!(budget.entry("ordinary:file\\name").is_ok());
    for name in ["", "../outside", "/outside", "a\0b"] {
        assert!(ListingBudget::default().entry(name).is_err());
    }
    assert!(
        ListingBudget::default()
            .entry(&"a".repeat(MAX_ENTRY_NAME + 1))
            .is_err()
    );
    let mut count = ListingBudget {
        entries: MAX_DIRECTORY_ENTRIES,
        ..Default::default()
    };
    assert!(count.entry("next").is_err());
    let mut bytes = ListingBudget {
        bytes: MAX_DIRECTORY_BYTES,
        ..Default::default()
    };
    assert!(bytes.entry("next").is_err());
    let mut pages = ListingBudget {
        pages: MAX_DIRECTORY_ENTRIES,
        ..Default::default()
    };
    assert!(pages.page().is_err());
}

async fn directory_open(peer: &mut DuplexStream) {
    assert_eq!(packet(peer).await[0], 1);
    send(peer, &[2, 0, 0, 0, 3]).await;
    let open = packet(peer).await;
    assert_eq!(open[0], 11);
    let mut handle = vec![102];
    handle.extend(request_id(&open).to_be_bytes());
    handle.extend(4u32.to_be_bytes());
    handle.extend(b"list");
    send(peer, &handle).await;
}
async fn directory_names(peer: &mut DuplexStream, id: u32, names: &[String], mode: u32) {
    let mut bytes = vec![104];
    bytes.extend(id.to_be_bytes());
    bytes.extend((names.len() as u32).to_be_bytes());
    for name in names {
        bytes.extend((name.len() as u32).to_be_bytes());
        bytes.extend(name.as_bytes());
        bytes.extend(0u32.to_be_bytes());
        bytes.extend(4u32.to_be_bytes());
        bytes.extend(mode.to_be_bytes());
    }
    send(peer, &bytes).await;
}

async fn page_request(peer: &mut DuplexStream) -> u32 {
    let read = packet(peer).await;
    assert_eq!(read[0], 12);
    request_id(&read)
}

async fn directory_close(peer: &mut DuplexStream) {
    let close = packet(peer).await;
    assert_eq!(close[0], 4);
    status(peer, request_id(&close), StatusCode::Ok).await;
}

#[tokio::test]
async fn rejected_directory_page_closes_its_remote_handle() {
    for name in ["../outside".into(), "x".repeat(MAX_ENTRY_NAME + 1)] {
        let (client, mut peer) = tokio::io::duplex(8192);
        let raw = RawSftpSession::new(client);
        let fake = tokio::spawn(async move {
            directory_open(&mut peer).await;
            let first = page_request(&mut peer).await;
            let _unanswered = page_request(&mut peer).await;
            directory_names(&mut peer, first, &[name], 0o100600).await;
            directory_close(&mut peer).await;
        });
        timeout(Duration::from_secs(3), raw.init())
            .await
            .unwrap()
            .unwrap();
        let sftp = Sftp {
            raw,
            atomic_replace: false,
        };
        assert!(
            timeout(Duration::from_secs(3), listing(&sftp, "/root"))
                .await
                .unwrap()
                .is_err()
        );
        timeout(Duration::from_secs(3), fake)
            .await
            .unwrap()
            .unwrap();
    }
}
#[tokio::test]
async fn listing_pipelines_eight_link_stats_and_preserves_server_order() {
    let (client, mut peer) = tokio::io::duplex(8192);
    let raw = RawSftpSession::new(client);
    let names: Vec<_> = (0..16).map(|n| format!("link-{n}")).collect();
    let expected = names.clone();
    let fake = tokio::spawn(async move {
        directory_open(&mut peer).await;
        let first = page_request(&mut peer).await;
        let last = page_request(&mut peer).await;
        directory_names(&mut peer, first, &names, 0o120777).await;
        status(&mut peer, last, StatusCode::Eof).await;
        for _ in 0..2 {
            let mut ids = Vec::new();
            // No response until the complete window arrives: sequential
            // enrichment would deadlock here and fail the timeout.
            for _ in 0..8 {
                let stat = packet(&mut peer).await;
                assert_eq!(stat[0], 17);
                ids.push(request_id(&stat));
            }
            for id in ids.into_iter().rev() {
                let mut attrs = vec![105];
                attrs.extend(id.to_be_bytes());
                attrs.extend(4u32.to_be_bytes());
                attrs.extend(0o040755u32.to_be_bytes());
                send(&mut peer, &attrs).await;
            }
        }
        directory_close(&mut peer).await;
    });
    timeout(Duration::from_secs(3), raw.init())
        .await
        .unwrap()
        .unwrap();
    let sftp = Sftp {
        raw,
        atomic_replace: false,
    };
    let entries = timeout(Duration::from_secs(3), listing(&sftp, "/root"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        entries
            .iter()
            .map(|entry| entry.name.clone())
            .collect::<Vec<_>>(),
        expected
    );
    assert!(
        entries
            .iter()
            .all(|entry| entry.kind == EntryKind::Directory && entry.is_symlink)
    );
    timeout(Duration::from_secs(3), fake)
        .await
        .unwrap()
        .unwrap();
}

async fn listing(sftp: &Sftp, path: &str) -> Result<Vec<DirEntry>, FsError> {
    let (mut reply, _result) = oneshot::channel();
    read_dir(sftp, path, ListingPurpose::Browse, &mut reply).await
}

#[tokio::test]
async fn walking_a_listing_keeps_link_flags_and_closes_without_target_requests() {
    let (client, mut peer) = tokio::io::duplex(8192);
    let raw = RawSftpSession::new(client);
    let fake = tokio::spawn(async move {
        directory_open(&mut peer).await;
        let first = page_request(&mut peer).await;
        let last = page_request(&mut peer).await;
        directory_names(&mut peer, first, &["link".into()], 0o120777).await;
        status(&mut peer, last, StatusCode::Eof).await;
        directory_close(&mut peer).await;
    });
    timeout(Duration::from_secs(3), raw.init())
        .await
        .unwrap()
        .unwrap();
    let sftp = Sftp {
        raw,
        atomic_replace: false,
    };
    let (mut reply, _result) = oneshot::channel();
    let entries = timeout(
        Duration::from_secs(3),
        read_dir(&sftp, "/root", ListingPurpose::Walk, &mut reply),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].name, "link");
    assert!(entries[0].is_symlink);
    timeout(Duration::from_secs(3), fake)
        .await
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn cancelling_a_listing_closes_its_handle_without_waiting_for_a_page() {
    let (client, mut peer) = tokio::io::duplex(8192);
    let raw = RawSftpSession::new(client);
    let (reading, started) = tokio::sync::oneshot::channel();
    let fake = tokio::spawn(async move {
        directory_open(&mut peer).await;
        let _first = page_request(&mut peer).await;
        let _second = page_request(&mut peer).await;
        reading.send(()).unwrap();
        directory_close(&mut peer).await;
    });
    raw.init().await.unwrap();
    let sftp = Sftp {
        raw,
        atomic_replace: false,
    };
    let (mut reply, result) = oneshot::channel();
    let (listing, ()) = tokio::join!(
        read_dir(&sftp, "/root", ListingPurpose::Browse, &mut reply),
        async {
            started.await.unwrap();
            drop(result);
        }
    );
    assert!(listing.is_err());
    timeout(Duration::from_secs(3), fake)
        .await
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn directory_pages_stay_in_request_order_and_only_the_prefix_before_eof_is_used() {
    let (client, mut peer) = tokio::io::duplex(8192);
    let raw = RawSftpSession::new(client);
    let fake = tokio::spawn(async move {
        directory_open(&mut peer).await;
        let first = page_request(&mut peer).await;
        let second = page_request(&mut peer).await;
        directory_names(&mut peer, second, &["b".into()], 0o100600).await;
        directory_names(&mut peer, first, &["a".into()], 0o100600).await;

        let mut window = Vec::new();
        for _ in 0..8 {
            window.push(page_request(&mut peer).await);
        }
        status(&mut peer, window[2], StatusCode::PermissionDenied).await;
        status(&mut peer, window[1], StatusCode::Eof).await;
        directory_names(&mut peer, window[0], &["c".into()], 0o100600).await;

        // Consuming the last page can refill one slot. The rest can remain
        // unanswered, including at the time we acknowledge the close.
        let next = packet(&mut peer).await;
        if next[0] == 12 {
            directory_close(&mut peer).await;
        } else {
            assert_eq!(next[0], 4);
            status(&mut peer, request_id(&next), StatusCode::Ok).await;
        }
    });
    timeout(Duration::from_secs(3), raw.init())
        .await
        .unwrap()
        .unwrap();
    let sftp = Sftp {
        raw,
        atomic_replace: false,
    };
    let result = timeout(Duration::from_secs(3), listing(&sftp, "/root"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        result
            .into_iter()
            .map(|entry| entry.name)
            .collect::<Vec<_>>(),
        ["a", "b", "c"]
    );
    fake.await.unwrap();
}
