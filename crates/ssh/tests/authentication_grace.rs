//! A server that expires its unauthenticated transport between asking and receiving a password.
use nocterm_session::{
    Auth, ConnectRequest, Event, HostKeyDecision, Prompt, PtySize, Secret, SecretRequest, Target,
    Transport,
};
use nocterm_ssh::{SshConfig, SshTransport};
use russh::{
    Channel, ChannelId, Disconnect, MethodKind, MethodSet, Pty,
    server::{self, ChannelOpenHandle, Msg, Session},
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};
use tokio::{sync::oneshot, time::timeout};

struct Server(Arc<AtomicUsize>);

impl server::Handler for Server {
    type Error = russh::Error;

    async fn auth_none(&mut self, _: &str) -> Result<server::Auth, Self::Error> {
        Ok(server::Auth::reject())
    }

    async fn auth_password(
        &mut self,
        _: &str,
        password: &str,
    ) -> Result<server::Auth, Self::Error> {
        self.0.fetch_add(1, Ordering::Relaxed);
        Ok(if password == "fresh answer" {
            server::Auth::Accept
        } else {
            server::Auth::reject()
        })
    }

    async fn channel_open_session(
        &mut self,
        _: Channel<Msg>,
        reply: ChannelOpenHandle,
        _: &mut Session,
    ) -> Result<(), Self::Error> {
        reply.accept().await;
        Ok(())
    }

    async fn pty_request(
        &mut self,
        channel: ChannelId,
        _: &str,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
        _: &[(Pty, u32)],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        session.channel_success(channel)?;
        Ok(())
    }

    async fn shell_request(
        &mut self,
        channel: ChannelId,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        session.channel_success(channel)?;
        Ok(())
    }
}

async fn password_question(
    session: &nocterm_session::Session,
) -> nocterm_session::Reply<Option<Secret>> {
    timeout(Duration::from_secs(5), async {
        loop {
            match session.next_event().await.unwrap() {
                Event::Prompt(Prompt::UnknownHostKey { reply, .. }) => {
                    reply.send(HostKeyDecision::AcceptOnce);
                }
                Event::Prompt(Prompt::Secret {
                    request: SecretRequest::Password { retry: false, .. },
                    reply,
                    ..
                }) => return reply,
                Event::Closed(reason) => panic!("closed before asking for a password: {reason:?}"),
                Event::Prompt(prompt) => panic!("unexpected prompt: {prompt:?}"),
                _ => {}
            }
        }
    })
    .await
    .unwrap()
}

fn password_server_config() -> Arc<server::Config> {
    let key = nocterm_ssh_keys::KeyMaterial::ed25519_from_seed(&[42; 32], "").unwrap();
    Arc::new(server::Config {
        keys: vec![russh::keys::PrivateKey::from_openssh(key.to_secret().expose()).unwrap()],
        methods: MethodSet::from([MethodKind::Password].as_slice()),
        auth_rejection_time: Duration::ZERO,
        ..Default::default()
    })
}

#[tokio::test]
async fn an_expired_password_question_reopens_the_link_and_asks_afresh() {
    let dir = tempfile::tempdir().unwrap();
    let config = password_server_config();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let attempts = Arc::new(AtomicUsize::new(0));
    let observed = attempts.clone();
    let (first, first_handle) = oneshot::channel();
    let (finished, first_finished) = oneshot::channel();
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let running = server::run_stream(config.clone(), stream, Server(observed.clone()))
            .await
            .unwrap();
        first.send(running.handle()).ok().unwrap();
        let _ = running.await;
        finished.send(()).unwrap();

        let (stream, _) = listener.accept().await.unwrap();
        let _ = server::run_stream(config, stream, Server(observed))
            .await
            .unwrap()
            .await;
    });
    let transport = SshTransport::new(SshConfig {
        known_hosts: dir.path().join("known_hosts"),
        ..Default::default()
    })
    .unwrap();
    let session = transport.open(ConnectRequest {
        target: Target::new("test", "127.0.0.1", port),
        auth: Auth::Password,
        launch: Default::default(),
        proxy: Default::default(),
        term: "xterm".into(),
        size: PtySize::default(),
        connect_timeout: Duration::from_secs(5),
        keepalive_interval: None,
        jumps: Vec::new(),
    });
    let expired = password_question(&session).await;
    let handle = first_handle.await.unwrap();
    handle
        .disconnect(
            Disconnect::ByApplication,
            "sign-in expired".into(),
            "en".into(),
        )
        .await
        .unwrap();
    timeout(Duration::from_secs(5), first_finished)
        .await
        .unwrap()
        .unwrap();
    // The server's end has closed; allow the independent client runtime to
    // process its disconnect before the user's answer arrives.
    tokio::time::sleep(Duration::from_millis(100)).await;
    expired.send(Some(Secret::new("expired answer")));

    let fresh = password_question(&session).await;
    assert_eq!(
        attempts.load(Ordering::Relaxed),
        0,
        "expired answer was not replayed"
    );
    fresh.send(Some(Secret::new("fresh answer")));
    timeout(Duration::from_secs(5), async {
        loop {
            match session.next_event().await.unwrap() {
                Event::Connected => break,
                Event::Closed(reason) => panic!("reopened link failed: {reason:?}"),
                Event::Prompt(prompt) => panic!("unexpected prompt: {prompt:?}"),
                _ => {}
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(attempts.load(Ordering::Relaxed), 1);
    session.close();
    server.abort();
}
