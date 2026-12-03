use std::io;

use futures::{
    AsyncBufReadExt, AsyncWriteExt, Sink, Stream,
    io::{AsyncRead, AsyncWrite, BufReader},
};

mod prompt_handoff;
mod prompt_segments;

pub(crate) use prompt_handoff::PromptHandoff;
use prompt_handoff::PromptWriter;

const MAX_INCOMING_LINE_BYTES: usize = 16 * 1024 * 1024;
// Each admitted image is encoded separately, so allow rounding at every block.
const MAX_ENCODED_ATTACHMENTS: usize = 4
    * (nocterm_ai::images::MAX_TOTAL_IMAGE_BYTES.div_ceil(3) + nocterm_ai::images::MAX_IMAGES - 1);
const MAX_OUTGOING_LINE_BYTES: usize = MAX_INCOMING_LINE_BYTES + MAX_ENCODED_ATTACHMENTS;

/// Reads without letting a malicious peer allocate an unbounded line.
pub(crate) async fn read_line<R: futures::io::AsyncBufRead + Unpin>(
    reader: &mut R,
    limit: usize,
) -> io::Result<Option<String>> {
    let mut bytes = Vec::new();
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            return if bytes.is_empty() {
                Ok(None)
            } else {
                Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "Protocol line missing newline",
                ))
            };
        }
        let end = memchr::memchr(b'\n', available);
        let payload_len = end.unwrap_or(available.len());
        if payload_len > limit - bytes.len() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Protocol line exceeds its limit",
            ));
        }
        bytes.extend_from_slice(&available[..payload_len]);
        reader.consume_unpin(payload_len + usize::from(end.is_some()));
        if end.is_some() {
            if bytes.last() == Some(&b'\r') {
                bytes.pop();
            }
            return String::from_utf8(bytes).map(Some).map_err(|_| {
                io::Error::new(io::ErrorKind::InvalidData, "Protocol line is not UTF-8")
            });
        }
    }
}

pub(crate) fn incoming<R: AsyncRead + Unpin + Send>(
    reader: R,
) -> impl Stream<Item = io::Result<String>> + Send {
    futures::stream::unfold(Some(BufReader::new(reader)), async |reader| {
        let mut reader = reader?;
        match read_line(&mut reader, MAX_INCOMING_LINE_BYTES).await {
            Ok(Some(line)) => Some((Ok(line), Some(reader))),
            Ok(None) => None,
            Err(error) => Some((Err(error), None)),
        }
    })
}

pub(crate) fn outgoing<W: AsyncWrite + Unpin + Send>(
    writer: W,
    prompts: PromptWriter,
) -> impl Sink<String, Error = io::Error> + Send {
    futures::sink::unfold(
        (writer, prompts),
        async |(mut writer, prompts), line: String| {
            if line.len() > MAX_OUTGOING_LINE_BYTES || line.contains('\n') {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Invalid outgoing protocol line",
                ));
            }
            if let Some((id, prompt)) = prompts.take(&line)? {
                for part in prompt_segments::encode(id, &prompt, MAX_OUTGOING_LINE_BYTES)? {
                    writer.write_all(part.bytes()).await?;
                }
            } else {
                writer.write_all(line.as_bytes()).await?;
            }
            writer.write_all(b"\n").await?;
            writer.flush().await?;
            Ok((writer, prompts))
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::{AsyncReadExt as _, SinkExt as _, StreamExt as _, pin_mut};

    #[test]
    fn fragmented_crlf_at_the_limit_keeps_the_next_message() {
        futures::executor::block_on(async {
            let mut reader =
                BufReader::with_capacity(2, futures::io::Cursor::new(b"abc\r\nnext\n"));
            assert_eq!(
                read_line(&mut reader, 4).await.unwrap().as_deref(),
                Some("abc")
            );
            assert_eq!(
                read_line(&mut reader, 4).await.unwrap().as_deref(),
                Some("next")
            );

            let mut reader = BufReader::with_capacity(2, futures::io::Cursor::new(b"abcd\r\n"));
            let error = read_line(&mut reader, 4).await.unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        });
    }

    #[test]
    #[ignore = "release performance fixture for bounded ACP and MCP line reads"]
    fn line_read_cost() {
        use std::{hint::black_box, io::Write as _, time::Instant};

        for (size, count) in [(96, 65_536), (MAX_INCOMING_LINE_BYTES, 16)] {
            let input = framed_payload(size);
            let mut reader = BufReader::new(futures::io::Cursor::new(input.as_slice()));
            let start = Instant::now();
            let mut capacity = 0;
            futures::executor::block_on(async {
                for _ in 0..count {
                    let line = read_line(&mut reader, size).await.unwrap().unwrap();
                    assert_eq!(black_box(line.as_bytes()).len(), size);
                    capacity = line.capacity();
                    reader.get_mut().set_position(0);
                }
            });
            writeln!(
                io::stdout().lock(),
                "ACP {size} bytes × {count}, {:?}, returned buffer {capacity} bytes",
                start.elapsed()
            )
            .unwrap();
        }

        for (size, count) in [(96, 65_536), (nocterm_ai::MAX_MCP_LINE, 256)] {
            let input = framed_payload(size);
            let mut reader = std::io::BufReader::new(io::Cursor::new(input.as_slice()));
            let start = Instant::now();
            let mut capacity = 0;
            for _ in 0..count {
                let line = crate::bridge::bounded_line(&mut reader, size)
                    .unwrap()
                    .unwrap();
                assert_eq!(black_box(line.as_bytes()).len(), size);
                capacity = line.capacity();
                reader.get_mut().set_position(0);
            }
            writeln!(
                io::stdout().lock(),
                "MCP {size} bytes × {count}, {:?}, returned buffer {capacity} bytes",
                start.elapsed()
            )
            .unwrap();
        }
    }

    fn framed_payload(size: usize) -> Vec<u8> {
        let mut input = Vec::with_capacity(size + 1);
        input.extend_from_slice(b"{\"text\":\"");
        input.resize(size - 2, b'x');
        input.extend_from_slice(b"\"}\n");
        input
    }

    #[test]
    fn incoming_agent_lines_keep_the_original_budget() {
        futures::executor::block_on(async {
            let input = futures::io::repeat(b'a').take((16 * 1024 * 1024 + 2) as u64);
            let lines = incoming(input);
            pin_mut!(lines);
            let error = lines.next().await.unwrap().unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData);
            assert!(lines.next().await.is_none());
        });
    }

    #[test]
    fn outgoing_lines_reject_over_budget_and_literal_line_breaks() {
        futures::executor::block_on(async {
            for line in ["a".repeat(MAX_OUTGOING_LINE_BYTES + 1), "{}\n{}".into()] {
                let (_, prompts) = PromptHandoff::channel();
                let writer = outgoing(futures::io::sink(), prompts);
                pin_mut!(writer);
                let error = writer.send(line).await.unwrap_err();
                assert_eq!(error.kind(), io::ErrorKind::InvalidData);
            }
        });
    }

    #[test]
    fn a_staged_prompt_writes_one_complete_line_with_the_sdk_request_id() {
        use nocterm_ai::model::content::{Content, Image};

        futures::executor::block_on(async {
            let data = "A".repeat(prompt_segments::MIN_SOURCE_BYTES) + "\n\"🖥";
            let image = Content::Image(Image::new(data, "image/png"));
            let text = Content::text("send\n\"");
            let content = vec![text, image];
            let (handoff, writer) = PromptHandoff::channel();
            let line = stage_line(&handoff, content.clone());
            let mut output = Vec::new();
            Box::pin(outgoing(&mut output, writer))
                .send(line)
                .await
                .unwrap();

            assert_eq!(output.last(), Some(&b'\n'));
            assert_eq!(output.iter().filter(|byte| **byte == b'\n').count(), 1);
            assert_eq!(
                serde_json::from_slice::<serde_json::Value>(&output).unwrap(),
                serde_json::json!({"jsonrpc":"2.0", "id":7, "method":"session/prompt",
                                   "params":{"sessionId":"test", "prompt":content}}),
            );
        });
    }

    #[test]
    fn an_oversized_staged_prompt_writes_no_prefix() {
        use nocterm_ai::model::content::{Content, Image};

        futures::executor::block_on(async {
            let text = Content::text("x".repeat(MAX_OUTGOING_LINE_BYTES));
            let data = "A".repeat(prompt_segments::MIN_SOURCE_BYTES);
            let image = Content::Image(Image::new(data, "image/png"));
            let (handoff, writer) = PromptHandoff::channel();
            let line = stage_line(&handoff, vec![text, image]);
            let mut output = Vec::new();
            let error = Box::pin(outgoing(&mut output, writer))
                .send(line)
                .await
                .unwrap_err();

            assert_eq!(error.kind(), io::ErrorKind::InvalidData);
            assert!(output.is_empty());
        });
    }

    fn stage_line(
        handoff: &PromptHandoff,
        content: Vec<nocterm_ai::model::content::Content>,
    ) -> String {
        use agent_client_protocol::{JsonRpcMessage, RawJsonRpcMessage};
        use agent_client_protocol_schema::v1::RequestId;
        use nocterm_ai::model::{ids::SessionId, session::PromptRequest};

        let request = crate::mapping::prompt(PromptRequest {
            session: SessionId::new("test"),
            content,
        });
        let message = handoff
            .stage(request)
            .unwrap()
            .to_untyped_message()
            .unwrap();
        let (method, params) = message.into_parts();
        serde_json::to_string(
            &RawJsonRpcMessage::request(method, params, RequestId::Number(7)).unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn bounds_lines_and_rejects_partial_or_invalid_utf8() {
        futures::executor::block_on(async {
            for bytes in [b"12345\n".as_slice(), b"abc".as_slice(), &[255, 10]] {
                assert!(
                    read_line(&mut futures::io::Cursor::new(bytes), 4)
                        .await
                        .is_err()
                );
            }
            let mut reader = futures::io::Cursor::new(b"abcd\nnext\n");
            assert_eq!(read_line(&mut reader, 4).await.unwrap().unwrap(), "abcd");
            assert_eq!(read_line(&mut reader, 4).await.unwrap().unwrap(), "next");
            assert!(read_line(&mut reader, 4).await.unwrap().is_none());
            let mut reader = futures::io::Cursor::new(b"abcde");
            let error = read_line(&mut reader, 4).await.unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        });
    }
}
