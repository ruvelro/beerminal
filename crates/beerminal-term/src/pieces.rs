//! Splits output into pieces small enough to track scrolling exactly.

/// Start of a private mode sequence such as "enter alternate screen".
const MODE_PREFIX: &[u8] = b"\x1b[?";
/// A mode sequence is at most this long.
const MODE_MAX_LEN: usize = 24;

/// Returns the length of the first piece of `data` (which must not be empty).
///
/// Pieces are at most `max` bytes, and a private mode sequence always gets a
/// piece of its own: switching screens must not share a piece with output
/// that scrolls, or the two effects could not be told apart.
pub(crate) fn next_piece(data: &[u8], max: usize) -> usize {
    if data.starts_with(MODE_PREFIX) {
        let window = &data[..data.len().min(MODE_MAX_LEN)];
        let end = window.iter().position(u8::is_ascii_alphabetic);
        return end.map_or(MODE_PREFIX.len(), |index| index + 1);
    }
    let limit = data.len().min(max.max(1));
    data[1..limit]
        .windows(MODE_PREFIX.len())
        .position(|window| window == MODE_PREFIX)
        .map_or(limit, |index| index + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(data: &[u8], max: usize) -> Vec<&[u8]> {
        let mut pieces = Vec::new();
        let mut rest = data;
        while !rest.is_empty() {
            let (piece, tail) = rest.split_at(next_piece(rest, max));
            pieces.push(piece);
            rest = tail;
        }
        pieces
    }

    #[test]
    fn plain_output_is_cut_by_size() {
        assert_eq!(split(b"abcdefgh", 3), [&b"abc"[..], b"def", b"gh"]);
    }

    #[test]
    fn mode_sequences_are_isolated() {
        let pieces = split(b"ls\r\n\x1b[?1049h\x1b[2Jvim", 64);
        assert_eq!(pieces, [&b"ls\r\n"[..], b"\x1b[?1049h", b"\x1b[2Jvim"]);
    }

    #[test]
    fn truncated_mode_sequence_still_makes_progress() {
        assert_eq!(split(b"\x1b[?", 64), [&b"\x1b[?"[..]]);
        assert_eq!(split(b"\x1b[?25", 64).concat(), b"\x1b[?25");
    }

    #[test]
    fn every_byte_is_kept_in_order() {
        let data = b"a\x1b[?1h\x1b[?25l\x1b[31mb\x1b[?1049l\r\n";
        assert_eq!(split(data, 5).concat(), data);
    }
}
