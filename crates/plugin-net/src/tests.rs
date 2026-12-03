//! Requests against a local server: what is sent, what comes back, and what never happens.

use std::{
    io::{BufRead as _, BufReader, Read as _, Write as _},
    net::TcpListener,
    sync::mpsc,
    thread,
};

use nocterm_plugin_api::{
    PluginNet,
    capability::net::{MAX_BYTES_RESPONSE, MAX_RESPONSE, Method, NetCall, Origin},
};

use crate::HttpPluginNet;

/// A server that answers one request with `reply` and reports the request it read.
fn serve_once(reply: &'static str) -> (String, mpsc::Receiver<String>) {
    serve_bytes(reply.as_bytes().to_vec())
}

/// A server that answers one request with the bytes `reply` and reports the request it read.
fn serve_bytes(reply: Vec<u8>) -> (String, mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a local port");
    let address = format!("http://{}", listener.local_addr().unwrap());
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let (stream, _) = listener.accept().expect("a connection");
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut head = String::new();
        let mut length = 0;
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                length = value.trim().parse().unwrap();
            }
            head.push_str(&line);
            if line == "\r\n" {
                break;
            }
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        head.push_str(&String::from_utf8_lossy(&body));
        let mut stream = stream;
        stream.write_all(&reply).unwrap();
        let _ = sender.send(head);
    });
    (address, receiver)
}

fn call(origin: &str, method: Method, path: &str, body: Option<&str>) -> NetCall {
    let origin = Origin::parse(origin).unwrap();
    NetCall {
        method,
        url: origin.url(path).unwrap(),
        origin,
        body: body.map(|body| body.as_bytes().to_vec()),
        bytes: false,
        credential: Some(("Authorization".into(), "Bearer a-key".into())),
    }
}

/// An answer of `body` with its length.
fn reply_with(body: &[u8]) -> Vec<u8> {
    let mut reply =
        format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len()).into_bytes();
    reply.extend_from_slice(body);
    reply
}

fn chunked_reply(body: &[u8]) -> Vec<u8> {
    let mut reply = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n".to_vec();
    for chunk in body.chunks(4 * 1024) {
        write!(reply, "{:x}\r\n", chunk.len()).unwrap();
        reply.extend_from_slice(chunk);
        reply.extend_from_slice(b"\r\n");
    }
    reply.extend_from_slice(b"0\r\n\r\n");
    reply
}

#[test]
fn a_bytes_request_sends_raw_bytes_and_answers_with_base64_of_every_byte() {
    let binary: Vec<u8> = (0..=255).collect();
    let (origin, seen) = serve_bytes(reply_with(&binary));
    let mut write = call(&origin, Method::Post, "/files/write?file=/a.bin", None);
    write.body = Some(b"raw text".to_vec());
    write.bytes = true;
    let answer = HttpPluginNet::new().send(&write);
    assert_eq!(answer.status, 200);
    assert_eq!(
        nocterm_plugin_api::base64::decode(&answer.body),
        Some(binary),
        "the answer keeps bytes that are not UTF-8"
    );
    let request = seen.recv().unwrap().to_ascii_lowercase();
    assert!(request.contains("content-type: application/octet-stream"));
    assert!(request.ends_with("raw text"));
}

#[test]
fn a_bytes_answer_larger_than_its_limit_is_refused_and_not_cut() {
    let large = vec![b'x'; MAX_BYTES_RESPONSE + 1];
    for reply in [reply_with(&large), chunked_reply(&large)] {
        let (origin, _seen) = serve_bytes(reply);
        let mut read = call(&origin, Method::Get, "/files/contents?file=/big", None);
        read.bytes = true;
        let answer = HttpPluginNet::new().send(&read);
        assert_eq!(answer.status, 0);
        assert!(answer.body.contains("larger than"), "{}", answer.body);
    }
}

#[test]
fn a_binary_body_at_the_limit_is_delivered_whole() {
    let body: Vec<u8> = (0..=255).cycle().take(MAX_BYTES_RESPONSE).collect();
    for reply in [reply_with(&body), chunked_reply(&body)] {
        let (origin, _) = serve_bytes(reply);
        let mut read = call(&origin, Method::Get, "/body", None);
        read.bytes = true;
        let answer = HttpPluginNet::new().send(&read);
        assert_eq!(answer.status, 200);
        assert_eq!(
            nocterm_plugin_api::base64::decode(&answer.body),
            Some(body.clone())
        );
    }
}

#[test]
fn a_request_carries_json_and_the_credential_and_answers_with_status_and_body() {
    let (origin, seen) = serve_once("HTTP/1.1 200 OK\r\nContent-Length: 13\r\n\r\n{\"servers\":1}");
    let answer = HttpPluginNet::new().send(&call(
        &origin,
        Method::Post,
        "/api/items/abc/start",
        Some("{\"action\":\"start\"}"),
    ));
    assert_eq!(answer.status, 200);
    assert_eq!(answer.body, "{\"servers\":1}");
    let request = seen.recv().unwrap().to_ascii_lowercase();
    assert!(request.starts_with("post /api/items/abc/start http/1.1"));
    assert!(request.contains("authorization: bearer a-key"));
    assert!(request.contains("content-type: application/json"));
    assert!(request.contains("accept: application/json"));
    assert!(!request.contains("cookie"));
    assert!(request.ends_with("{\"action\":\"start\"}"));
}

#[test]
fn a_redirect_is_answered_as_it_came_and_never_followed() {
    let (origin, _) = serve_once(
        "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:9/steal\r\nContent-Length: 0\r\n\r\n",
    );
    let answer = HttpPluginNet::new().send(&call(&origin, Method::Get, "/x", None));
    assert_eq!(answer.status, 302);
}

#[test]
fn an_answer_is_cut_at_the_response_limit() {
    let mut body = vec![b'x'; MAX_RESPONSE - 1];
    body.extend_from_slice("界".as_bytes());
    for reply in [reply_with(&body), chunked_reply(&body)] {
        let (origin, _) = serve_bytes(reply);
        let answer = HttpPluginNet::new().send(&call(&origin, Method::Get, "/big", None));
        assert_eq!(answer.status, 200);
        assert_eq!(answer.body, String::from_utf8_lossy(&body[..MAX_RESPONSE]));
    }
}

#[test]
fn a_body_delimited_by_connection_close_keeps_every_byte() {
    let message = "hello 界".repeat(8 * 1024);
    let mut reply = b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n".to_vec();
    reply.extend_from_slice(message.as_bytes());
    let (origin, _) = serve_bytes(reply);
    let answer = HttpPluginNet::new().send(&call(&origin, Method::Get, "/body", None));
    assert_eq!(answer.status, 200);
    assert_eq!(answer.body, message);
}

#[test]
fn a_body_that_breaks_off_early_reports_failure() {
    let (origin, _) =
        serve_once("HTTP/1.1 200 OK\r\nContent-Length: 262144\r\nConnection: close\r\n\r\na");
    let answer = HttpPluginNet::new().send(&call(&origin, Method::Get, "/body", None));
    assert_eq!(answer.status, 0);
    assert!(answer.body.starts_with("the answer broke off"));
}

#[test]
fn a_call_whose_address_left_its_origin_is_not_sent() {
    let mut stray = call("http://127.0.0.1:9", Method::Get, "/x", None);
    stray.url = "http://127.0.0.2:9/x".into();
    let answer = HttpPluginNet::new().send(&stray);
    assert_eq!(answer.status, 0);
    assert!(answer.body.contains("origin"), "{}", answer.body);
}

#[test]
fn an_unreachable_server_is_a_status_zero_answer_in_plain_words() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    let answer = HttpPluginNet::new().send(&call(&origin, Method::Get, "/x", None));
    assert_eq!(answer.status, 0);
    assert!(!answer.body.contains("127.0.0.1"), "{}", answer.body);
}

fn concurrent_reads(
    client: &HttpPluginNet,
    reply: &[u8],
    expected: &str,
    workers: usize,
) -> std::time::Duration {
    let calls: Vec<_> = (0..workers)
        .map(|_| {
            let (origin, received) = serve_bytes(reply.to_vec());
            (call(&origin, Method::Get, "/body", None), received)
        })
        .collect();
    let ready = std::sync::Barrier::new(workers);
    thread::scope(|scope| {
        let jobs: Vec<_> = calls
            .into_iter()
            .map(|(call, received)| {
                let ready = &ready;
                scope.spawn(move || {
                    ready.wait();
                    let start = std::time::Instant::now();
                    let answer = client.send(&call);
                    let elapsed = start.elapsed();
                    assert_eq!(answer.status, 200);
                    assert_eq!(answer.body, expected);
                    assert!(received.recv().unwrap().starts_with("GET /body "));
                    elapsed
                })
            })
            .collect();
        jobs.into_iter()
            .map(|job| job.join().unwrap())
            .max()
            .unwrap()
    })
}

#[test]
#[ignore = "release measurement of real fixed-length and streaming responses"]
fn measure_plugin_http_body_reads() {
    const REPEATS: usize = 11;
    let client = HttpPluginNet::new();
    let body = "x".repeat(MAX_RESPONSE);
    for (framing, reply) in [
        ("length", reply_with(body.as_bytes())),
        ("chunked", chunked_reply(body.as_bytes())),
    ] {
        for workers in [1, 8] {
            let mut samples = [std::time::Duration::ZERO; REPEATS];
            for sample in &mut samples {
                *sample = concurrent_reads(&client, &reply, &body, workers);
            }
            samples.sort_unstable();
            writeln!(
                std::io::stdout().lock(),
                "framing={framing} requests={workers} median_batch_request={:?}",
                samples[REPEATS / 2]
            )
            .unwrap();
        }
    }
}
