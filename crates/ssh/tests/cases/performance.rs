use super::*;
use nocterm_session::fs::{RemoteDownload, RemoteFs, UploadMode};
use std::{
    io::{self, Write as _},
    time::Instant,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _},
    net::{TcpListener, TcpStream},
    sync::mpsc,
    time::sleep_until,
};

/// The two directions each delay the byte stream without imposing a delay
/// after every individual read. Pending data is bounded by the channel.
async fn delayed_copy(
    mut input: impl AsyncRead + Unpin,
    mut output: impl AsyncWrite + Unpin,
    delay: Duration,
) -> io::Result<()> {
    let (send, mut receive) = mpsc::channel::<(tokio::time::Instant, Vec<u8>)>(32);
    let read = async {
        loop {
            let mut bytes = vec![0; 32 * 1024];
            let count = input.read(&mut bytes).await?;
            if count == 0 {
                return Ok(());
            }
            bytes.truncate(count);
            if send
                .send((tokio::time::Instant::now() + delay, bytes))
                .await
                .is_err()
            {
                return Ok(());
            }
        }
    };
    let write = async {
        while let Some((deadline, bytes)) = receive.recv().await {
            if !delay.is_zero() {
                sleep_until(deadline).await;
            }
            output.write_all(&bytes).await?;
        }
        output.shutdown().await
    };
    let ((), ()) = tokio::try_join!(read, write)?;
    Ok(())
}

async fn connect_proxy(
    sshd: &Sshd,
    delay: Duration,
) -> (ConnectRequest, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut request = sshd.request();
    request.target.port = listener.local_addr().unwrap().port();
    let port = sshd.port();
    let proxy = tokio::spawn(async move {
        let (mut client, _) = listener.accept().await.unwrap();
        let mut server = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        client.set_nodelay(true).unwrap();
        server.set_nodelay(true).unwrap();
        let (client_read, client_write) = client.split();
        let (server_read, server_write) = server.split();
        let _ = tokio::try_join!(
            delayed_copy(client_read, server_write, delay),
            delayed_copy(server_read, client_write, delay)
        );
    });
    (request, proxy)
}

async fn read_exactly(mut reader: Box<dyn RemoteDownload>, expected: &[u8], batch: usize) {
    let mut offset = 0;
    loop {
        let chunks = reader.read_batch(32 * 1024, batch).await.unwrap();
        if chunks.is_empty() {
            break;
        }
        for chunk in chunks {
            let next = offset + chunk.len();
            assert_eq!(chunk, expected[offset..next]);
            offset = next;
        }
    }
    reader.close().await.unwrap();
    assert_eq!(offset, expected.len());
}

#[tokio::test]
#[ignore = "manual real loopback SFTP performance fixture"]
async fn sftp_read_and_listing_at_controlled_latency() {
    const FILE_BYTES: usize = 4 * 1024 * 1024;
    const DIRECTORY_FILES: usize = 2_000;
    let sshd = Sshd::start().expect("performance fixture needs local OpenSSH");
    let files = sshd.root().join("entries");
    fs::create_dir(&files).unwrap();
    for index in 0..DIRECTORY_FILES {
        fs::write(files.join(format!("{index:05}.data")), []).unwrap();
    }
    let source = sshd.root().join("payload");
    let data: Vec<_> = (0..FILE_BYTES).map(|n| (n % 251) as u8).collect();
    fs::write(&source, &data).unwrap();

    for one_way_ms in [0, 15, 50] {
        let delay = Duration::from_millis(one_way_ms);
        let (request, proxy) = connect_proxy(&sshd, delay).await;
        let transport = sshd.transport("plain");
        let started = Instant::now();
        let session = transport.open(request);
        connect(&session, accept).await;
        let open_ms = started.elapsed().as_secs_f64() * 1000.;
        let remote = session.fs().unwrap();
        // Warm the subsystem before timing the listing or read.
        assert!(remote.read_dir(files.to_str().unwrap()).await.is_ok());
        for run in 1..=3 {
            let began = Instant::now();
            let listed = remote.read_dir(files.to_str().unwrap()).await.unwrap();
            let listing_ms = began.elapsed().as_secs_f64() * 1000.;
            assert_eq!(listed.len(), DIRECTORY_FILES);
            writeln!(
                io::stdout().lock(),
                "one_way={one_way_ms}ms run={run}: connect={open_ms:.2}ms, list={listing_ms:.2}ms"
            )
            .unwrap();
            for batch in if run % 2 == 0 { [8, 1] } else { [1, 8] } {
                let began = Instant::now();
                let reader = remote.download(source.to_str().unwrap()).await.unwrap();
                read_exactly(reader, &data, batch).await;
                writeln!(
                    io::stdout().lock(),
                    "one_way={one_way_ms}ms run={run}: read batch {batch}={:.2}ms",
                    began.elapsed().as_secs_f64() * 1000.
                )
                .unwrap();
            }
        }
        session.close();
        closed(&session, no_prompts).await;
        proxy.abort();
    }
}

#[tokio::test]
#[ignore = "manual real loopback SFTP directory performance fixture"]
async fn sftp_directory_pages_and_links_at_controlled_latency() {
    use std::collections::BTreeMap;
    use std::os::unix::fs::symlink;

    let sshd = Sshd::start().expect("performance fixture needs local OpenSSH");
    let target = sshd.root().join("target");
    fs::create_dir(&target).unwrap();
    let mut directories = Vec::new();

    for (label, count, links) in [("small", 32, 0), ("large", 2048, 0), ("links", 512, 64)] {
        let path = sshd.root().join(label);
        fs::create_dir(&path).unwrap();
        let mut expected = BTreeMap::new();
        for index in 0..count {
            let name = format!("{index:05}.data");
            let is_link = index < links;
            if is_link {
                symlink(&target, path.join(&name)).unwrap();
            } else {
                fs::write(path.join(&name), []).unwrap();
            }
            let kind = if is_link {
                EntryKind::Directory
            } else {
                EntryKind::File
            };
            expected.insert(name, (kind, is_link));
        }
        directories.push((label, path, expected));
    }

    for one_way_ms in [0, 15, 50] {
        let (request, proxy) = connect_proxy(&sshd, Duration::from_millis(one_way_ms)).await;
        let transport = sshd.transport("plain");
        let session = transport.open(request);
        connect(&session, accept).await;
        let remote = session.fs().unwrap();
        assert_eq!(
            remote
                .read_dir(directories[0].1.to_str().unwrap())
                .await
                .unwrap()
                .len(),
            32
        );
        for run in 1..=3 {
            for (label, path, expected) in &directories {
                for walk in [run % 2 == 0, run % 2 != 0] {
                    let began = Instant::now();
                    let path = path.to_str().unwrap();
                    let listed = if walk {
                        remote.read_dir_for_walk(path).await.unwrap()
                    } else {
                        remote.read_dir(path).await.unwrap()
                    };
                    let ms = began.elapsed().as_secs_f64() * 1000.;
                    assert_eq!(listed.len(), expected.len());
                    let mut remaining = expected.clone();
                    for entry in listed {
                        let (kind, is_link) = remaining.remove(&entry.name).unwrap();
                        assert_eq!(entry.is_symlink, is_link);
                        if !walk || !is_link {
                            assert_eq!(entry.kind, kind);
                        }
                    }
                    assert!(remaining.is_empty());
                    writeln!(
                        io::stdout().lock(),
                        "one_way={one_way_ms}ms run={run} walk={walk}: {label}={ms:.2}ms"
                    )
                    .unwrap();
                }
            }
        }
        session.close();
        closed(&session, no_prompts).await;
        proxy.abort();
    }
}

async fn echo_samples(session: &Session, phase: &str) -> Vec<(Instant, Duration)> {
    let mut samples = Vec::with_capacity(16);
    for index in 0..16 {
        let token = format!("{phase}-{index:02}");
        let sent = Instant::now();
        assert!(session.input(format!("{token}\r")));
        output_containing(session, &format!("reply:{token}")).await;
        samples.push((sent, sent.elapsed()));
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    samples
}

async fn upload_exactly(remote: &dyn RemoteFs, destination: &Path, data: &[u8]) {
    let path = destination.to_str().unwrap();
    let mut upload = remote.upload(path, UploadMode::Create).await.unwrap();
    for batch in data.chunks(8 * 32 * 1024) {
        let chunks = batch.chunks(32 * 1024).map(<[u8]>::to_vec).collect();
        upload.write_batch(chunks).await.unwrap();
    }
    upload.finish().await.unwrap();
}

fn echo_latency(samples: impl Iterator<Item = Duration>) -> (usize, f64, f64) {
    let mut ms: Vec<_> = samples.map(|sample| sample.as_secs_f64() * 1000.).collect();
    assert!(
        ms.len() >= 2,
        "need multiple echo samples during the measured phase"
    );
    ms.sort_by(f64::total_cmp);
    (ms.len(), ms[ms.len() / 2], ms[ms.len() - 1])
}

#[tokio::test]
#[ignore = "manual loopback SFTP and terminal performance fixture"]
async fn terminal_echo_during_batched_file_transfers() {
    let sshd = Sshd::start().expect("performance fixture needs local OpenSSH");
    let download = sshd.root().join("download");
    for (one_way_ms, mib_per_file, lanes) in [(0, 64, 3), (15, 4, 2), (50, 4, 2)] {
        let data: Vec<_> = (0..mib_per_file * 1024 * 1024)
            .map(|index| (index % 251) as u8)
            .collect();
        fs::write(&download, &data).unwrap();
        let (request, proxy) = if one_way_ms == 0 {
            (sshd.request(), None)
        } else {
            let (request, proxy) = connect_proxy(&sshd, Duration::from_millis(one_way_ms)).await;
            (request, Some(proxy))
        };
        let transport = sshd.transport("plain");
        let session = transport.open(request);
        connect(&session, accept).await;
        let remote = session.fs().unwrap();
        assert!(remote.stat(download.to_str().unwrap()).await.is_ok());
        assert!(session.input(
            "stty -echo; printf 'nocterm-%s\\n' ready; while IFS= read -r line; do printf 'reply:%s\\n' \"$line\"; done\r"
        ));
        output_containing(&session, "nocterm-ready").await;
        let (_, idle_median, idle_max) = echo_latency(
            echo_samples(&session, "idle")
                .await
                .into_iter()
                .map(|(_, duration)| duration),
        );
        let destinations: Vec<_> = (0..lanes)
            .map(|index| sshd.root().join(format!("upload-{index}")))
            .collect();
        let traffic = async {
            let read = || async {
                let reader = remote.download(download.to_str().unwrap()).await.unwrap();
                read_exactly(reader, &data, 8).await;
            };
            let uploads = futures::future::join_all(
                destinations
                    .iter()
                    .map(|path| upload_exactly(remote.as_ref(), path, &data)),
            );
            let reads = futures::future::join_all((0..lanes).map(|_| read()));
            tokio::join!(
                async {
                    reads.await;
                    Instant::now()
                },
                async {
                    uploads.await;
                    Instant::now()
                }
            )
        };
        let start = Instant::now();
        let ((read_end, write_end), samples) =
            tokio::join!(traffic, echo_samples(&session, "loaded"));
        let (overlap, loaded_median, loaded_max) = echo_latency(
            samples
                .into_iter()
                .filter(|(sent, _)| *sent < read_end.min(write_end))
                .map(|(_, duration)| duration),
        );
        for destination in destinations {
            assert_eq!(fs::read(&destination).unwrap(), data);
            fs::remove_file(&destination).unwrap();
        }
        writeln!(
            io::stdout().lock(),
            "one_way={one_way_ms}ms {lanes} uploads + {lanes} downloads of {mib_per_file}MiB: idle median/max {idle_median:.2}/{idle_max:.2} ms, loaded {loaded_median:.2}/{loaded_max:.2} ms ({overlap} samples), downloads {:.2} ms, uploads {:.2} ms",
            (read_end - start).as_secs_f64() * 1000.,
            (write_end - start).as_secs_f64() * 1000.
        )
        .unwrap();
        session.close();
        closed(&session, no_prompts).await;
        if let Some(proxy) = proxy {
            proxy.abort();
        }
    }
}

#[tokio::test]
#[ignore = "manual parallel SSH login fixture"]
async fn parallel_ssh_logins_with_a_large_known_hosts_file() {
    let sshd = Sshd::start_with("MaxStartups 64:30:128").expect("fixture needs local OpenSSH");
    let transport = sshd.transport("plain");
    let key = fs::read_to_string(sshd.root().join("host_key.pub")).unwrap();
    let known_hosts = sshd.root().join("known_hosts");
    for (shape, count) in [
        ("plain sparse", 32),
        ("plain sparse", 12_000),
        ("hashed sparse", 12_000),
        ("plain dense", 12_000),
    ] {
        let mut trust = io::BufWriter::new(fs::File::create(&known_hosts).unwrap());
        let target = sshd.host_label();
        for index in 0..count {
            if index == 0 || shape == "plain dense" {
                writeln!(trust, "{target} {}", key.trim_end()).unwrap();
            } else {
                writeln!(trust, "record-{index:05}.example {}", key.trim_end()).unwrap();
            }
        }
        trust.flush().unwrap();
        drop(trust);
        if shape == "hashed sparse" {
            assert!(
                std::process::Command::new("ssh-keygen")
                    .args(["-q", "-H", "-f"])
                    .arg(&known_hosts)
                    .output()
                    .unwrap()
                    .status
                    .success()
            );
        }

        let start = Instant::now();
        let sessions: Vec<_> = (0..12).map(|_| transport.open(sshd.request())).collect();
        let mut ready = futures::future::join_all(sessions.iter().enumerate().map(
            |(index, session)| async move {
                connect(session, no_prompts).await;
                assert!(session.input(format!("printf 'ready-%s\\n' {index}\r")));
                // The carriage return/newline anchors the end of the response token.
                output_containing(session, &format!("ready-{index}\r\n")).await;
                start.elapsed()
            },
        ))
        .await;
        ready.sort_unstable();
        writeln!(
            io::stdout().lock(),
            "{count} {shape} host records, {} ready PTYs, median {:.2} ms, last {:.2} ms",
            sessions.len(),
            ready[ready.len() / 2].as_secs_f64() * 1000.,
            ready.last().unwrap().as_secs_f64() * 1000.,
        )
        .unwrap();
        for session in &sessions {
            session.close();
        }
        for session in &sessions {
            assert_eq!(closed(session, no_prompts).await, CloseReason::ClosedByUser);
        }
    }
}
