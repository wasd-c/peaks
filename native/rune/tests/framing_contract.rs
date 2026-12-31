#![forbid(unsafe_code)]

//! Framing only, not a JSON parser or a live sidecar test. The adjacent
//! generate_frames.py --check compares this corpus with the shared contract.

use peaks_rune::{read_frame, write_frame};
use std::io::{BufReader, Cursor};

const CORPUS: &str = include_str!("bridge-contract.ndjson");

#[test]
fn requests_match_the_electron_wire_bytes() {
    let lines: Vec<_> = CORPUS.lines().collect();
    assert!(!lines.is_empty() && lines.len().is_multiple_of(2));
    let mut wire = Vec::new();
    let mut expected = String::new();
    for pair in lines.chunks_exact(2) {
        write_frame(&mut wire, pair[0]).expect("write fixture");
        expected.push_str(pair[0]);
        expected.push('\n');
    }
    assert!(
        expected.contains("雪Éclair"),
        "exercise a multi-byte request"
    );
    assert_eq!(wire, expected.as_bytes());
}

#[test]
fn python_responses_preserve_order_across_windows_and_unix_pipe_boundaries() {
    let replies: Vec<_> = CORPUS.lines().skip(1).step_by(2).collect();
    assert!(replies.iter().any(|line| line.contains("\"errorType\"")));
    assert!(replies.iter().any(|line| line.contains("\\u96ea")));
    for delimiter in ["\r\n", "\n"] {
        let wire = replies.join(delimiter) + delimiter;
        for chunk in [1, 2, 7, 127, 4096] {
            let mut reader = BufReader::with_capacity(chunk, Cursor::new(wire.as_bytes()));
            for expected in &replies {
                assert_eq!(
                    read_frame(&mut reader).expect("read fixture").as_deref(),
                    Some(*expected)
                );
            }
            assert!(read_frame(&mut reader).unwrap().is_none());
        }
    }
}
