use super::*;
use futures::future::join_all;
use std::{io::Write as _, time::Instant};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::watch,
    task::{JoinHandle, JoinSet},
};

/// Forwards real SSH sessions and resets only the links accepted before a cut.
async fn faultable_route(upstream_port: u16) -> (u16, watch::Sender<usize>, JoinHandle<()>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (cuts, generation) = watch::channel(0);
    let proxy = tokio::spawn(async move {
        let mut links = JoinSet::new();
        loop {
            tokio::select! {
                joined = links.join_next(), if !links.is_empty() => {
                    joined.unwrap().unwrap();
                }
                accepted = listener.accept() => {
                    let (mut client, _) = accepted.unwrap();
                    let mut generation = generation.clone();
                    generation.borrow_and_update();
                    links.spawn(async move {
                        let mut upstream = TcpStream::connect(("127.0.0.1", upstream_port)).await.unwrap();
                        client.set_nodelay(true).unwrap();
                        upstream.set_nodelay(true).unwrap();
                        tokio::select! {
                            cut = generation.changed() => {
                                cut.unwrap();
                                client.set_zero_linger().unwrap();
                                upstream.set_zero_linger().unwrap();
                            }
                            _ = tokio::io::copy_bidirectional(&mut client, &mut upstream) => {}
                        }
                    });
                }
            }
        }
    });
    (port, cuts, proxy)
}

async fn round_trip(session: &Session, tag: &str) {
    // Keep the expected marker out of the input echo.
    assert!(session.input(format!("printf '%s%s\\n' 'recovery-' '{tag}'\r")));
    output_containing(session, &format!("recovery-{tag}")).await;
}

async fn exercise_recovery(width: usize, cycles: usize) {
    let Some(sshd) = Sshd::start_with("MaxStartups 64:30:128\nForceCommand /bin/sh -i\n") else {
        return;
    };
    let (proxy_port, cuts, proxy) = faultable_route(sshd.port()).await;
    let host_key = fs::read_to_string(sshd.root().join("host_key.pub")).unwrap();
    fs::write(
        sshd.root().join("known_hosts"),
        format!(
            "[127.0.0.1]:{} {}\n[127.0.0.1]:{proxy_port} {}\n",
            sshd.port(),
            host_key.trim(),
            host_key.trim(),
        ),
    )
    .unwrap();

    let transport = sshd.transport("plain");
    let mut routed = sshd.request();
    routed.target.port = proxy_port;
    let survivor = transport.open(sshd.request());
    connect(&survivor, no_prompts).await;
    let mut active: Vec<_> = (0..width).map(|_| transport.open(routed.clone())).collect();
    join_all(
        active
            .iter()
            .enumerate()
            .map(|(index, session)| async move {
                connect(session, no_prompts).await;
                round_trip(session, &format!("initial-{index}")).await;
            }),
    )
    .await;

    for cycle in 0..cycles {
        let fault = Instant::now();
        cuts.send(cycle + 1).unwrap();
        let lost_times = join_all(active.iter().map(|session| async {
            let reason = closed(session, no_prompts).await;
            assert!(
                matches!(reason, CloseReason::Failed(SessionError::ConnectionLost(_))),
                "{reason:?}"
            );
            fault.elapsed()
        }))
        .await;
        let reopen = Instant::now();
        active = (0..width).map(|_| transport.open(routed.clone())).collect();
        let first_output = join_all(
            active
                .iter()
                .enumerate()
                .map(|(index, session)| async move {
                    connect(session, no_prompts).await;
                    round_trip(session, &format!("reopened-{cycle}-{index}")).await;
                    reopen.elapsed()
                }),
        );
        let survivor_tag = format!("survivor-{cycle}");
        let (outputs, ()) = tokio::join!(first_output, round_trip(&survivor, &survivor_tag));
        writeln!(
            std::io::stdout().lock(),
            "{width} links, batch {}: last ConnectionLost {:.3} ms, last fresh shell reply {:.3} ms",
            cycle + 1,
            lost_times.into_iter().max().unwrap().as_secs_f64() * 1_000.,
            outputs.into_iter().max().unwrap().as_secs_f64() * 1_000.,
        )
        .unwrap();
    }

    let sessions = active.iter().chain(std::iter::once(&survivor));
    for session in sessions.clone() {
        session.close();
    }
    join_all(sessions.map(|session| async {
        assert_eq!(closed(session, no_prompts).await, CloseReason::ClosedByUser);
    }))
    .await;
    proxy.abort();
    assert!(proxy.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn a_reset_ssh_link_can_be_reopened_while_an_unaffected_session_stays_live() {
    exercise_recovery(1, 1).await;
}

#[tokio::test]
#[ignore = "manual loopback SSH recovery latency fixture"]
async fn measure_recovery_after_a_burst_of_ssh_link_resets() {
    for width in [1, 8, 16, 16, 8, 1] {
        exercise_recovery(width, 4).await;
    }
}
