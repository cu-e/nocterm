extern crate std;

use crate::{mdast::Node, to_html, to_mdast, ParseOptions};
use alloc::{format, string::String, vec::Vec};

fn transcript(rows: usize) -> (String, Vec<usize>) {
    let mut input = String::new();
    let mut starts = Vec::with_capacity(rows);
    for row in 0..rows {
        starts.push(input.len());
        input.push_str(&format!(
            "Row {}: [open][shared] and **bold *nested*** with `code`.\n\n",
            row
        ));
    }
    input.push_str("[shared]: https://example.org/path \"Title\"\n");
    (input, starts)
}

#[test]
fn edited_events_keep_late_links_and_source_offsets_in_a_long_document() {
    let (input, starts) = transcript(512);
    let root = match to_mdast(&input, &ParseOptions::gfm()).unwrap() {
        Node::Root(root) => root,
        _ => panic!("expected a document"),
    };

    assert_eq!(root.children.len(), starts.len() + 1);
    for (index, start) in starts.into_iter().enumerate() {
        let paragraph = match &root.children[index] {
            Node::Paragraph(paragraph) => paragraph,
            _ => panic!("expected a paragraph"),
        };
        assert_eq!(paragraph.position.as_ref().unwrap().start.offset, start);
        assert!(paragraph.children.iter().any(|node| {
            matches!(node, Node::LinkReference(link) if link.identifier == "shared")
        }));
        assert!(paragraph.children.iter().any(|node| {
            matches!(node, Node::Strong(strong) if strong.children.iter().any(|child| matches!(child, Node::Emphasis(_))))
        }));
    }
    assert_eq!(
        to_html(&transcript(1).0),
        "<p>Row 0: <a href=\"https://example.org/path\" title=\"Title\">open</a> and <strong>bold <em>nested</em></strong> with <code>code</code>.</p>\n"
    );
}

#[test]
#[ignore = "manual dense Markdown parser workload"]
fn measure_dense_transcript_parsing() {
    let (input, _) = transcript(4_096);
    let options = ParseOptions::gfm();
    let mut elapsed = Vec::new();
    for _ in 0..7 {
        let started = std::time::Instant::now();
        let parsed = to_mdast(&input, &options).unwrap();
        elapsed.push(started.elapsed());
        assert_eq!(parsed.children().unwrap().len(), 4_097);
    }
    elapsed.sort_unstable();
    std::println!(
        "input_bytes={} parse_median_us={}",
        input.len(),
        elapsed[3].as_micros()
    );
}
