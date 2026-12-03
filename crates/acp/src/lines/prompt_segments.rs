use std::io::{self, Write};

use agent_client_protocol_schema::v1::{JsonRpcMessage, Request, RequestId};

use crate::mapping::OutgoingPrompt;

use super::prompt_handoff::PROMPT_METHOD;

const MIN_FRAGMENT_BYTES: usize = 4096;
pub(super) const MIN_SOURCE_BYTES: usize = 1024 * 1024;

pub(super) fn encode(
    id: RequestId,
    prompt: &OutgoingPrompt,
    limit: usize,
) -> io::Result<impl Iterator<Item = Part<'_>>> {
    let mut line = Collector {
        sources: prompt
            .images()
            .filter(|data| data.len() >= MIN_SOURCE_BYTES)
            .map(str::as_bytes)
            .collect(),
        parts: Vec::new(),
        inline: Vec::new(),
        remaining: limit,
    };
    let request = Request {
        id,
        method: PROMPT_METHOD.into(),
        params: Some(prompt),
    };
    serde_json::to_writer(&mut line, &JsonRpcMessage::wrap(request))
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    line.finish_inline();
    Ok(line.parts.into_iter())
}

pub(super) enum Part<'a> {
    Inline(Vec<u8>),
    Borrowed(&'a [u8]),
}

impl Part<'_> {
    pub(super) fn bytes(&self) -> &[u8] {
        match self {
            Self::Inline(bytes) => bytes,
            Self::Borrowed(bytes) => bytes,
        }
    }
}

struct Collector<'a> {
    sources: Vec<&'a [u8]>,
    parts: Vec<Part<'a>>,
    inline: Vec<u8>,
    remaining: usize,
}

impl<'a> Collector<'a> {
    fn fragment(&self, bytes: &[u8]) -> Option<&'a [u8]> {
        // The JSON writer forwards fragments from string values. Recover a
        // slice only from a known live source; other bytes remain owned.
        let address = bytes.as_ptr().addr();
        self.sources.iter().find_map(|source| {
            let start = address.checked_sub(source.as_ptr().addr())?;
            let end = start.checked_add(bytes.len())?;
            source.get(start..end)
        })
    }

    fn finish_inline(&mut self) {
        if !self.inline.is_empty() {
            self.parts
                .push(Part::Inline(std::mem::take(&mut self.inline)));
        }
    }
}

impl Write for Collector<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.remaining = self
            .remaining
            .checked_sub(bytes.len())
            .ok_or(io::ErrorKind::FileTooLarge)?;
        if bytes.len() >= MIN_FRAGMENT_BYTES
            && let Some(fragment) = self.fragment(bytes)
        {
            self.finish_inline();
            self.parts.push(Part::Borrowed(fragment));
        } else {
            self.inline.extend_from_slice(bytes);
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.finish_inline();
        Ok(())
    }
}
