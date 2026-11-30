//! Separates shell marks from ordinary terminal output in a byte stream.

/// How a mark starts: `ESC ] 7717 ;`.
const MARK_PREFIX: &[u8] = b"\x1b]7717;";
const BEL: u8 = 0x07;
const ESC: u8 = 0x1b;
/// Marks longer than this are not marks; the bytes are passed through. The
/// limit is generous because the list of command names can be large.
const MAX_MARK_LEN: usize = 512 * 1024;

/// A piece of the stream, in order.
#[derive(Debug, PartialEq, Eq)]
pub enum Segment<'a> {
    /// Bytes for the terminal emulator.
    Output(&'a [u8]),
    /// The payload of a mark (everything after the prefix, without terminator).
    Mark(&'a [u8]),
}

/// Incremental scanner; marks may be split across any number of reads.
#[derive(Debug, Default)]
pub struct MarkScanner {
    /// Bytes of a sequence that may turn out to be a mark, starting at its ESC.
    candidate: Vec<u8>,
}

impl MarkScanner {
    /// Scans `input`, calling `emit` for each piece. Every input byte ends up
    /// in exactly one segment, or is held until the next call decides.
    pub fn feed(&mut self, input: &[u8], mut emit: impl FnMut(Segment<'_>)) {
        let mut rest = input;
        while !rest.is_empty() {
            if self.candidate.is_empty() {
                let plain = rest
                    .iter()
                    .position(|byte| *byte == ESC)
                    .unwrap_or(rest.len());
                if plain > 0 {
                    emit(Segment::Output(&rest[..plain]));
                }
                rest = &rest[plain..];
                if let Some((&escape, tail)) = rest.split_first() {
                    self.candidate.push(escape);
                    rest = tail;
                }
            } else if self.advance(rest[0], &mut emit) {
                rest = &rest[1..];
            }
        }
    }

    /// Feeds one byte to the candidate. Returns `false` if the byte was not
    /// consumed because the candidate was abandoned and it must be rescanned.
    fn advance(&mut self, byte: u8, emit: &mut impl FnMut(Segment<'_>)) -> bool {
        let len = self.candidate.len();
        if len < MARK_PREFIX.len() {
            if byte == MARK_PREFIX[len] {
                self.candidate.push(byte);
                return true;
            }
            return self.abandon(emit);
        }
        let after_escape = self.candidate.last() == Some(&ESC);
        match byte {
            BEL if !after_escape => self.complete(len, emit),
            b'\\' if after_escape => self.complete(len - 1, emit),
            _ if after_escape || len >= MAX_MARK_LEN => return self.abandon(emit),
            _ => self.candidate.push(byte),
        }
        true
    }

    fn complete(&mut self, payload_end: usize, emit: &mut impl FnMut(Segment<'_>)) {
        emit(Segment::Mark(
            &self.candidate[MARK_PREFIX.len()..payload_end],
        ));
        self.candidate.clear();
    }

    /// The candidate is not a mark: pass its bytes through as output.
    fn abandon(&mut self, emit: &mut impl FnMut(Segment<'_>)) -> bool {
        emit(Segment::Output(&self.candidate));
        self.candidate.clear();
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Feeds `chunks` and returns (all output bytes, mark payloads).
    fn scan(chunks: &[&[u8]]) -> (Vec<u8>, Vec<Vec<u8>>) {
        let mut scanner = MarkScanner::default();
        let (mut output, mut marks) = (Vec::new(), Vec::new());
        for chunk in chunks {
            scanner.feed(chunk, |segment| match segment {
                Segment::Output(bytes) => output.extend_from_slice(bytes),
                Segment::Mark(payload) => marks.push(payload.to_vec()),
            });
        }
        (output, marks)
    }

    #[test]
    fn plain_output_passes_through() {
        let (output, marks) = scan(&[b"hola \x1b[31mrojo\x1b[0m"]);
        assert_eq!(output, b"hola \x1b[31mrojo\x1b[0m");
        assert!(marks.is_empty());
    }

    #[test]
    fn marks_are_extracted_in_order() {
        let (output, marks) = scan(&[b"a\x1b]7717;n;one\x07b\x1b]7717;n;two\x1b\\c"]);
        assert_eq!(output, b"abc");
        assert_eq!(marks, [b"n;one".to_vec(), b"n;two".to_vec()]);
    }

    #[test]
    fn marks_split_at_every_position_are_still_found() {
        let stream = b"x\x1b]7717;n;event;k=v\x07y";
        for cut in 1..stream.len() {
            let (output, marks) = scan(&[&stream[..cut], &stream[cut..]]);
            assert_eq!(output, b"xy", "cut at {cut}");
            assert_eq!(marks, [b"n;event;k=v".to_vec()], "cut at {cut}");
        }
    }

    #[test]
    fn other_escape_sequences_are_untouched() {
        let stream: &[u8] = b"\x1b]0;title\x07\x1b]7;file:///x\x07\x1b]77170;no\x07\x1b\x1b[1m";
        let (output, marks) = scan(&[stream]);
        assert_eq!(output, stream);
        assert!(marks.is_empty());
    }

    #[test]
    fn oversized_or_broken_marks_become_output() {
        let mut long = b"\x1b]7717;".to_vec();
        long.extend(std::iter::repeat_n(b'a', MAX_MARK_LEN + 10));
        long.push(BEL);
        let (output, marks) = scan(&[&long]);
        assert_eq!(output, long);
        assert!(marks.is_empty());

        let (output, marks) = scan(&[b"\x1b]7717;n;x\x1b[0mfin"]);
        assert_eq!(output, b"\x1b]7717;n;x\x1b[0mfin");
        assert!(marks.is_empty());
    }
}
