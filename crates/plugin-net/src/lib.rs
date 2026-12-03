//! The network of user plugins: the `PluginNet` port of `nocterm-plugin-api` over a blocking
//! HTTP client.
//!
//! Owns: the client configuration (no cookies, no redirects followed, a timeout, rustls), the
//! check that the parsed address is still at the origin the user entered, the request headers
//! (`Accept`, `Content-Type` JSON or raw bytes, the credential header, a plugin user agent),
//! reading at most `MAX_RESPONSE` bytes of an answer, and for a `bytes` request answering with
//! base64 of at most `MAX_BYTES_RESPONSE` bytes, refusing a larger answer rather than cutting it.
//! Does not own: which address or credential a request carries (the host builds the call from
//! the plugin's settings), rate limits, consent, or delivering the answer to the plugin.
//! Ports used: none. Ports provided: `PluginNet`. Settings: none. Globals: none.
//! Invariants: a request never leaves the origin it was built for; a redirect is answered as
//! it came, never followed; the credential is sent only in its header and never logged; a
//! failure is a status-0 answer with words for the plugin, not an error of the application.
//! Calls block: the host runs them on a background thread.

use std::{
    io::{self, Read as _},
    time::Duration,
};

use nocterm_plugin_api::{
    PluginNet,
    capability::net::{MAX_BYTES_RESPONSE, MAX_RESPONSE, Method, NetAnswer, NetCall, TIMEOUT_MS},
};

/// The client user plugins' requests go through.
pub struct HttpPluginNet {
    client: Option<reqwest::blocking::Client>,
}

impl Default for HttpPluginNet {
    fn default() -> Self {
        Self::new()
    }
}

impl HttpPluginNet {
    pub fn new() -> Self {
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_millis(u64::from(TIMEOUT_MS)))
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!("nocterm-plugin/", env!("CARGO_PKG_VERSION")))
            .build()
            .ok();
        Self { client }
    }
}

impl PluginNet for HttpPluginNet {
    fn send(&self, call: &NetCall) -> NetAnswer {
        let Some(client) = &self.client else {
            return NetAnswer::failed("the HTTP client could not start");
        };
        let url = match checked_url(call) {
            Ok(url) => url,
            Err(answer) => return answer,
        };
        let mut request = match call.method {
            Method::Get => client.get(url),
            Method::Post => client.post(url),
            Method::Put => client.put(url),
            Method::Delete => client.delete(url),
        }
        .header(reqwest::header::ACCEPT, "application/json");
        if let Some(body) = &call.body {
            let kind = if call.bytes {
                "application/octet-stream"
            } else {
                "application/json"
            };
            request = request
                .header(reqwest::header::CONTENT_TYPE, kind)
                .body(body.clone());
        }
        if let Some((header, value)) = &call.credential {
            request = request.header(header.as_str(), value.as_str());
        }
        match request.send() {
            Ok(response) if call.bytes => answer_bytes(response),
            Ok(response) => answer(response),
            Err(error) => NetAnswer::failed(failure(&error)),
        }
    }
}

/// The address as the client parses it, refused unless it is at the call's origin.
fn checked_url(call: &NetCall) -> Result<reqwest::Url, NetAnswer> {
    let url = reqwest::Url::parse(&call.url)
        .map_err(|_| NetAnswer::failed("the address could not be read"))?;
    let scheme = if call.origin.is_secure() {
        "https"
    } else {
        "http"
    };
    let authority = match (url.host_str(), url.port()) {
        (Some(host), Some(port)) => format!("{host}:{port}"),
        (Some(host), None) => host.to_owned(),
        (None, _) => String::new(),
    };
    let same = url.scheme() == scheme
        && url.username().is_empty()
        && url.password().is_none()
        && authority.eq_ignore_ascii_case(call.origin.authority());
    if same {
        Ok(url)
    } else {
        Err(NetAnswer::failed(
            "the address left the origin set in the settings",
        ))
    }
}

fn answer(response: reqwest::blocking::Response) -> NetAnswer {
    let status = response.status().as_u16();
    let bytes = match read_body(response, MAX_RESPONSE) {
        Ok(bytes) => bytes,
        Err(error) => return NetAnswer::failed(format!("the answer broke off: {error}")),
    };
    // Reuse a full buffer for valid text. Finalize a partially filled buffer as
    // compact text so the response event does not keep the spare read capacity.
    let body = if bytes.capacity() == bytes.len() {
        String::from_utf8(bytes)
            .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned())
    } else {
        String::from_utf8_lossy(&bytes).into_owned()
    };
    NetAnswer { status, body }
}

/// The answer to a `bytes` request: its bytes as base64, or status 0 when there are more than
/// [`MAX_BYTES_RESPONSE`], since a cut file would be a wrong one.
fn answer_bytes(response: reqwest::blocking::Response) -> NetAnswer {
    let status = response.status().as_u16();
    let bytes = match read_body(response, MAX_BYTES_RESPONSE + 1) {
        Ok(bytes) => bytes,
        Err(error) => return NetAnswer::failed(format!("the answer broke off: {error}")),
    };
    if bytes.len() > MAX_BYTES_RESPONSE {
        return NetAnswer::failed(format!(
            "the answer is larger than {} KiB",
            MAX_BYTES_RESPONSE / 1024
        ));
    }
    NetAnswer {
        status,
        body: nocterm_plugin_api::base64::encode(&bytes),
    }
}

fn read_body(response: reqwest::blocking::Response, limit: usize) -> io::Result<Vec<u8>> {
    const PREFIX: usize = 8 * 1024;
    let length = response.content_length();
    let mut reader = response.take(limit as u64);
    let Some(length) = length else {
        return read_stream(&mut reader, PREFIX.min(limit), limit);
    };
    let expected = length.min(limit as u64) as usize;
    // Wait for a prefix before reserving a large advertised body.
    let mut bytes = Vec::with_capacity(expected.min(PREFIX));
    if expected > PREFIX {
        reader
            .by_ref()
            .take(PREFIX as u64)
            .read_to_end(&mut bytes)?;
        if bytes.len() == PREFIX {
            bytes.reserve_exact(expected - PREFIX);
        }
    }
    reader.read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn read_stream(reader: &mut impl io::Read, mut end: usize, limit: usize) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    loop {
        reader
            .by_ref()
            .take((end - bytes.len()) as u64)
            .read_to_end(&mut bytes)?;
        if bytes.len() < end || end == limit {
            return Ok(bytes);
        }

        // The stream may end at a buffer boundary. Grow only after reading more.
        let mut next = [0];
        match reader.read(&mut next) {
            Ok(0) => return Ok(bytes),
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
        end = (end * 2).min(limit);
        bytes.reserve_exact(end - bytes.len());
        bytes.push(next[0]);
    }
}

/// Words for a failed request, without the address or anything the request carried.
fn failure(error: &reqwest::Error) -> &'static str {
    if error.is_timeout() {
        "the server did not answer in time"
    } else if error.is_connect() {
        "the server could not be reached"
    } else {
        "the request failed"
    }
}

#[cfg(test)]
mod tests;
