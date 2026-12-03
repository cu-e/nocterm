use super::*;
#[cfg(unix)]
use std::io::Read;

/// Reads like `Read::read`, retrying when a signal meant for another
/// test (a reaped child, say) interrupts the timed socket read.
#[cfg(unix)]
fn read_uninterrupted(socket: &mut Socket, buf: &mut [u8]) -> io::Result<usize> {
    loop {
        match socket.read(buf) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            result => return result,
        }
    }
}
fn bridge(dir: &tempfile::TempDir) -> BridgeServer {
    BridgeServer::new(
        Paths::rooted_at(dir.path()),
        RelayCommand {
            program: std::env::current_exe().unwrap(),
            args: vec!["agent-bridge".into()],
        },
    )
}
fn variable(registration: &BridgeRegistration, name: &str) -> String {
    let (_, value) = registration
        .launch()
        .env
        .iter()
        .find(|(key, _)| key == name)
        .unwrap();
    value.clone()
}
fn endpoint(registration: &BridgeRegistration) -> String {
    variable(registration, ENDPOINT_VARIABLE)
}
fn token(registration: &BridgeRegistration) -> String {
    variable(registration, TOKEN_VARIABLE)
}
#[test]
fn launches_the_relay_under_the_chat_server_name() {
    let dir = tempfile::tempdir().unwrap();
    let registration = bridge(&dir).register().unwrap();
    let server = registration.endpoint();
    assert_eq!(server.name, format!("nocterm-{}", registration.id));
    assert_eq!(server.launch.program, std::env::current_exe().unwrap());
    assert_eq!(server.launch.args, ["agent-bridge"]);
    let names: Vec<_> = server.launch.env.iter().map(|v| v.0.as_str()).collect();
    assert_eq!(names, [ENDPOINT_VARIABLE, TOKEN_VARIABLE]);
}
#[test]
#[cfg(unix)]
fn reports_why_the_listener_could_not_open() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("run"), b"not a directory").unwrap();
    let paths = Paths::rooted_at(dir.path());
    let expected = format!("Bridge error: {}", paths.ensure_runtime_dir().unwrap_err());
    let error = bridge(&dir).register().err().expect("registration fails");
    assert_eq!(error.to_string(), expected);
}
#[test]
fn refuses_a_registration_whose_relay_program_is_gone() {
    let dir = tempfile::tempdir().unwrap();
    let server = BridgeServer::new(
        Paths::rooted_at(dir.path()),
        RelayCommand {
            program: dir.path().join("nocterm (deleted)"),
            args: vec!["agent-bridge".into()],
        },
    );
    let error = server.register().err().unwrap();
    let error = error.to_string();
    assert!(error.contains("nocterm (deleted)"), "{error}");
    assert!(error.contains("Restart nocterm"), "{error}");
}
fn connected(registration: &BridgeRegistration) -> Socket {
    let endpoint = endpoint(registration);
    let address = endpoint
        .strip_prefix("unix:")
        .or_else(|| endpoint.strip_prefix("tcp:"))
        .unwrap();
    let socket = Socket::connect(address).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    socket
}
fn authenticated(registration: &BridgeRegistration) -> (Socket, BufReader<Socket>) {
    let mut socket = connected(registration);
    writeln!(
        socket,
        "{}",
        serde_json::json!({"token":token(registration)})
    )
    .unwrap();
    let reader = BufReader::new(socket.try_clone().unwrap());
    (socket, reader)
}
fn initialize(socket: &mut impl Write, reader: &mut impl BufRead) {
    writeln!(socket,"{}",serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test","version":"1"}}})).unwrap();
    let response: Value =
        serde_json::from_str(&bounded_line(reader, 1024 * 1024).unwrap().unwrap()).unwrap();
    assert_eq!(response["id"], 1);
    assert_eq!(response["result"]["serverInfo"]["name"], "nocterm");
}
#[test]
fn authenticates_routes_and_revokes_pending_calls() {
    let dir = tempfile::tempdir().unwrap();
    let server = bridge(&dir);
    let mut registration = server.register().unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let endpoint = endpoint(&registration);
        let path = endpoint.strip_prefix("unix:").unwrap();
        assert_eq!(
            std::fs::metadata(path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    let (mut socket, mut reader) = authenticated(&registration);
    initialize(&mut socket, &mut reader);
    writeln!(socket,"{}",serde_json::json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"list_terminals","arguments":{}}})).unwrap();
    let call = server.calls().recv_blocking().unwrap();
    assert_eq!(call.registration_id, registration.id);
    assert!(matches!(call.call, nocterm_ai::TerminalCall::ListTerminals));
    call.respond
        .send(Ok(serde_json::json!([{"id":"t1"}])))
        .unwrap();
    let response: Value =
        serde_json::from_str(&bounded_line(&mut reader, 1024 * 1024).unwrap().unwrap()).unwrap();
    assert!(
        response["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("t1")
    );
    writeln!(socket,"{}",serde_json::json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"list_terminals"}})).unwrap();
    let pending = server.calls().recv_blocking().unwrap();
    registration.revoke();
    assert!(
        bounded_line(&mut reader, 1024 * 1024)
            .unwrap_or(None)
            .is_none()
    );
    for _ in 0..100 {
        if pending.respond.is_canceled() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(pending.respond.is_canceled());
}
fn listed(socket: &mut impl Write, reader: &mut impl BufRead, id: u64) -> Vec<String> {
    writeln!(
        socket,
        "{}",
        serde_json::json!({"jsonrpc":"2.0","id":id,"method":"tools/list"})
    )
    .unwrap();
    let response: Value =
        serde_json::from_str(&bounded_line(reader, 1024 * 1024).unwrap().unwrap()).unwrap();
    assert_eq!(response["id"], id);
    response["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap().to_owned())
        .collect()
}
#[test]
fn idle_connections_keep_serving_tools_after_initialize_and_reconnect() {
    let dir = tempfile::tempdir().unwrap();
    let server = bridge(&dir);
    let registration = server.register().unwrap();
    for _ in 0..2 {
        let (mut socket, mut reader) = authenticated(&registration);
        initialize(&mut socket, &mut reader);
        for id in 2..=3 {
            // Let the server reach its next read with no request buffered.
            std::thread::sleep(Duration::from_millis(50));
            assert!(listed(&mut socket, &mut reader, id).contains(&"list_terminals".to_owned()));
        }
        socket.shutdown(std::net::Shutdown::Both).unwrap();
    }
}
#[test]
fn a_chat_offering_file_tools_tells_its_agent_to_list_them() {
    let dir = tempfile::tempdir().unwrap();
    let server = bridge(&dir);
    let registration = server.register().unwrap();
    let (mut socket, mut reader) = authenticated(&registration);
    initialize(&mut socket, &mut reader);
    assert!(!listed(&mut socket, &mut reader, 2).contains(&"read_file".to_owned()));
    registration.offer(ToolOffer::new(true));
    let notice: Value =
        serde_json::from_str(&bounded_line(&mut reader, 1024 * 1024).unwrap().unwrap()).unwrap();
    assert_eq!(notice["method"], "notifications/tools/list_changed");
    assert!(notice.get("id").is_none());
    assert!(listed(&mut socket, &mut reader, 3).contains(&"read_file".to_owned()));
    registration.offer(ToolOffer::new(true));
    registration.offer(ToolOffer::default());
    let notice: Value =
        serde_json::from_str(&bounded_line(&mut reader, 1024 * 1024).unwrap().unwrap()).unwrap();
    assert_eq!(
        notice["method"], "notifications/tools/list_changed",
        "the same offer again sends nothing; a change does"
    );
    assert!(!listed(&mut socket, &mut reader, 4).contains(&"read_file".to_owned()));
}
#[test]
#[cfg(unix)]
fn rejects_bad_tokens_and_limits_thread_connections() {
    let dir = tempfile::tempdir().unwrap();
    let server = bridge(&dir);
    let registration = server.register().unwrap();
    let mut bad = Socket::connect(endpoint(&registration).strip_prefix("unix:").unwrap()).unwrap();
    bad.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    writeln!(bad, "{}", serde_json::json!({"token":"00".repeat(32)})).unwrap();
    let mut bytes = [0u8; 1];
    assert_eq!(read_uninterrupted(&mut bad, &mut bytes).unwrap(), 0);
    let mut live = Vec::new();
    for _ in 0..4 {
        let (mut socket, mut reader) = authenticated(&registration);
        initialize(&mut socket, &mut reader);
        live.push((socket, reader));
    }
    let (_, mut reader) = authenticated(&registration);
    assert!(bounded_line(&mut reader, 1024).unwrap_or(None).is_none());
    drop(live);
}
#[test]
fn stop_cleans_listener_and_allows_reenable() {
    let dir = tempfile::tempdir().unwrap();
    let server = bridge(&dir);
    let first = server.register().unwrap();
    let (mut socket, mut reader) = authenticated(&first);
    initialize(&mut socket, &mut reader);
    server.stop();
    #[cfg(unix)]
    assert!(!std::path::Path::new(endpoint(&first).strip_prefix("unix:").unwrap()).exists());
    assert!(bounded_line(&mut reader, 1024).unwrap_or(None).is_none());
    let second = server.register().unwrap();
    assert_ne!(endpoint(&first), endpoint(&second));
    assert_ne!(token(&first), token(&second));
    let (mut socket, mut reader) = authenticated(&second);
    initialize(&mut socket, &mut reader);
}
#[test]
fn actual_stdio_relay_roundtrip() {
    #[derive(Clone)]
    struct Output(Arc<Mutex<Vec<u8>>>);
    impl Write for Output {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let server = bridge(&dir);
    let registration = server.register().unwrap();
    let input = concat!(
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\"}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\"}\n"
    );
    let bytes = Arc::new(Mutex::new(Vec::new()));
    crate::run_relay(
        io::Cursor::new(input.as_bytes().to_vec()),
        Output(bytes.clone()),
        &endpoint(&registration),
        &token(&registration),
    )
    .unwrap();
    let output = String::from_utf8(bytes.lock().unwrap().clone()).unwrap();
    let responses: Vec<Value> = output
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(responses.len(), 2);
    let names: std::collections::BTreeSet<_> = responses[1]["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    let catalog: std::collections::BTreeSet<_> =
        ToolOffer::default().tools().map(|spec| spec.name).collect();
    assert_eq!(
        names, catalog,
        "a chat offers its terminal tools from the start"
    );
    for transfer in ["transfer_files", "read_transfer", "cancel_transfer"] {
        assert!(names.contains(transfer));
    }
}
#[test]
#[cfg(unix)]
fn bounds_unauthenticated_connections_and_protocol_lines() {
    let dir = tempfile::tempdir().unwrap();
    let server = bridge(&dir);
    let registration = server.register().unwrap();
    let endpoint = endpoint(&registration);
    let path = endpoint.strip_prefix("unix:").unwrap();
    let mut oversized = Socket::connect(path).unwrap();
    oversized
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    oversized.write_all(&[b'x'; 514]).unwrap();
    let mut byte = [0u8; 1];
    assert!(read_uninterrupted(&mut oversized, &mut byte).unwrap_or(0) == 0);
    let (mut socket, mut reader) = authenticated(&registration);
    initialize(&mut socket, &mut reader);
    let mut bytes = vec![b'x'; nocterm_ai::MAX_MCP_LINE + 1];
    bytes.push(b'\n');
    let _ = socket.write_all(&bytes);
    assert!(bounded_line(&mut reader, 1024).unwrap_or(None).is_none());
    let connections: Vec<_> = (0..64).map(|_| Socket::connect(path).unwrap()).collect();
    for _ in 0..100 {
        if server.inner.connections.load(Ordering::Acquire) == 64 {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(server.inner.connections.load(Ordering::Acquire), 64);
    let mut rejected = Socket::connect(path).unwrap();
    rejected
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    assert_eq!(read_uninterrupted(&mut rejected, &mut byte).unwrap(), 0);
    drop(connections);
    server.stop();
    for _ in 0..100 {
        if server.inner.connections.load(Ordering::Acquire) == 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(server.inner.connections.load(Ordering::Acquire), 0);
}

#[test]
fn rejected_requests_reach_the_chat_and_keep_the_json_rpc_error() {
    let dir = tempfile::tempdir().unwrap();
    let server = bridge(&dir);
    let registration = server.register().unwrap();
    let (mut socket, mut reader) = authenticated(&registration);
    initialize(&mut socket, &mut reader);
    for (tool, arguments) in [
        ("unknown_tool", serde_json::json!({"argument":"bad"})),
        (
            "exec_command",
            serde_json::json!({"terminal_id":"t1","program":"sh","timeout_ms":1_800_000}),
        ),
        ("exec_command", serde_json::json!({"program":42})),
    ] {
        writeln!(socket,"{}",serde_json::json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":tool,"arguments":arguments}})).unwrap();
        let rejection = server.rejections().recv_blocking().unwrap();
        assert_eq!(rejection.registration_id, registration.id);
        assert_eq!(rejection.tool, tool);
        assert_eq!(rejection.arguments, arguments);
        assert!(!rejection.error.is_empty());
        let response: Value =
            serde_json::from_str(&bounded_line(&mut reader, 1024 * 1024).unwrap().unwrap())
                .unwrap();
        assert_eq!(response["id"], 9);
        assert_eq!(response["error"]["code"], -32602);
        assert!(response.get("result").is_none());
    }
}

/// A real bidirectional pipe for the relay's standard input/output, kept open while it idles.
fn relayed(
    registration: &BridgeRegistration,
) -> (
    std::net::TcpStream,
    BufReader<std::net::TcpStream>,
    std::thread::JoinHandle<io::Result<()>>,
) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let socket = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    let (pipe, _) = listener.accept().unwrap();
    let endpoint = endpoint(registration);
    let token = token(registration);
    let relay =
        std::thread::spawn(move || crate::run_relay(pipe.try_clone()?, pipe, &endpoint, &token));
    let reader = BufReader::new(socket.try_clone().unwrap());
    (socket, reader, relay)
}

fn next_call(server: &BridgeServer) -> BridgeCall {
    futures::executor::block_on(async {
        let calls = server.calls();
        match select(
            Box::pin(calls.recv()),
            Box::pin(async_io::Timer::after(Duration::from_secs(2))),
        )
        .await
        {
            Either::Left((call, _)) => call.expect("bridge routes the tool call"),
            Either::Right(_) => panic!("bridge did not route the tool call before the deadline"),
        }
    })
}

#[test]
fn stdio_tools_survive_idle_beyond_authentication_timeout_and_refresh() {
    let dir = tempfile::tempdir().unwrap();
    let server = bridge(&dir);
    let registration = server.register().unwrap();
    for _ in 0..2 {
        let (mut socket, mut reader, relay) = relayed(&registration);
        initialize(&mut socket, &mut reader);
        assert!(listed(&mut socket, &mut reader, 2).contains(&"list_terminals".to_owned()));
        // Authentication's five-second deadline must not limit an established session.
        std::thread::sleep(Duration::from_secs(6));
        writeln!(
            socket,
            "{}",
            serde_json::json!({"jsonrpc":"2.0","id":3,"method":"ping"})
        )
        .unwrap();
        let ping: Value = serde_json::from_str(
            &bounded_line(&mut reader, 1024)
                .unwrap()
                .expect("idle relay stays connected"),
        )
        .unwrap();
        assert_eq!(ping["id"], 3);
        assert_eq!(ping["result"], serde_json::json!({}));
        assert!(listed(&mut socket, &mut reader, 4).contains(&"list_terminals".to_owned()));
        writeln!(socket, "{}", serde_json::json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"list_terminals","arguments":{}}})).unwrap();
        let call = next_call(&server);
        assert_eq!(call.registration_id, registration.id);
        assert!(matches!(call.call, nocterm_ai::TerminalCall::ListTerminals));
        call.respond
            .send(Ok(serde_json::json!([{"id":"t1"}])))
            .unwrap();
        let reply: Value =
            serde_json::from_str(&bounded_line(&mut reader, 4096).unwrap().unwrap()).unwrap();
        assert_eq!(reply["id"], 5);
        assert!(
            reply["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("t1")
        );
        socket.shutdown(std::net::Shutdown::Write).unwrap();
        assert!(bounded_line(&mut reader, 4096).unwrap().is_none());
        relay.join().unwrap().unwrap();
    }
}

#[test]
fn pipelined_authentication_keeps_the_buffered_initialize_request() {
    let dir = tempfile::tempdir().unwrap();
    let server = bridge(&dir);
    let registration = server.register().unwrap();
    let mut socket = connected(&registration);
    let input = format!(
        "{}\n{}\n",
        serde_json::json!({"token":token(&registration)}),
        serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize"})
    );
    socket.write_all(input.as_bytes()).unwrap();
    let mut reader = BufReader::new(socket.try_clone().unwrap());
    let reply: Value =
        serde_json::from_str(&bounded_line(&mut reader, 4096).unwrap().unwrap()).unwrap();
    assert_eq!(reply["id"], 1);
    assert_eq!(reply["result"]["serverInfo"]["name"], "nocterm");
    assert!(listed(&mut socket, &mut reader, 2).contains(&"list_terminals".to_owned()));
}

#[test]
fn unauthenticated_connections_still_expire() {
    let dir = tempfile::tempdir().unwrap();
    let server = bridge(&dir);
    let registration = server.register().unwrap();
    let socket = connected(&registration);
    socket
        .set_read_timeout(Some(Duration::from_secs(8)))
        .unwrap();
    let mut reader = BufReader::new(socket);
    assert!(bounded_line(&mut reader, 4096).unwrap().is_none());
}

#[test]
fn fragmented_crlf_at_the_limit_keeps_the_next_relay_message() {
    let mut reader = BufReader::with_capacity(2, io::Cursor::new(b"abc\r\nnext\n"));
    assert_eq!(
        bounded_line(&mut reader, 4).unwrap().as_deref(),
        Some("abc")
    );
    assert_eq!(
        bounded_line(&mut reader, 4).unwrap().as_deref(),
        Some("next")
    );

    let mut reader = BufReader::with_capacity(2, io::Cursor::new(b"abcd\r\n"));
    let error = bounded_line(&mut reader, 4).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
}

#[test]
fn over_limit_relay_message_fails_even_without_a_newline() {
    let mut reader = io::Cursor::new(b"abcde");
    let error = bounded_line(&mut reader, 4).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
}
