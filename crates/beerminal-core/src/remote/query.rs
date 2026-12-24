//! The questions that can be asked of a remote shell.

use std::path::PathBuf;

/// The key sequence the remote shell's integration is bound to.
const REQUEST_KEY: &[u8] = b"\x1b[7717~";
/// Ends a request (the ASCII record separator).
const REQUEST_END: u8 = 0x1e;

/// A question about the remote machine's files.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Query {
    /// The entries of a directory.
    List(PathBuf),
    /// The contents of a (small, text) file.
    Read(PathBuf),
    /// The end of a text file that may be large.
    Tail(PathBuf),
}

/// The bytes to type to the remote shell to ask `query` as request `id`.
///
/// The path is encoded so that it cannot contain the separators of the
/// request nor any control character, whatever the user typed.
#[must_use]
pub fn encode_request(id: u64, query: &Query) -> Vec<u8> {
    let (operation, path) = match query {
        Query::List(path) => ("ls", path),
        Query::Read(path) => ("cat", path),
        Query::Tail(path) => ("tail", path),
    };
    let mut request = REQUEST_KEY.to_vec();
    request.extend(format!("{id};{operation};").into_bytes());
    for byte in path.to_string_lossy().bytes() {
        // The backslash too: bash's decoder would take it as an escape.
        if byte.is_ascii_control() || matches!(byte, b'%' | b';' | b'\\' | 0x7f) {
            request.extend(format!("%{byte:02X}").into_bytes());
        } else {
            request.push(byte);
        }
    }
    request.push(REQUEST_END);
    request
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_name_the_operation_and_the_path() {
        let request = encode_request(12, &Query::List(PathBuf::from("/srv/mi sitio")));
        assert_eq!(request, b"\x1b[7717~12;ls;/srv/mi sitio\x1e");
        let request = encode_request(3, &Query::Read(PathBuf::from("/etc/hosts")));
        assert_eq!(request, b"\x1b[7717~3;cat;/etc/hosts\x1e");
        let request = encode_request(4, &Query::Tail(PathBuf::from("/root/.bash_history")));
        assert_eq!(request, b"\x1b[7717~4;tail;/root/.bash_history\x1e");
    }

    #[test]
    fn separators_and_control_characters_cannot_be_smuggled_in() {
        let path = PathBuf::from("/tmp/a;b%c\x1e\x1b[201~\rrm -rf x");
        let request = encode_request(1, &Query::List(path));
        let body = &request[REQUEST_KEY.len()..request.len() - 1];
        assert_eq!(body.iter().filter(|byte| **byte == b';').count(), 2, "only the two separators");
        assert!(body.iter().all(|byte| !byte.is_ascii_control()));
        assert_eq!(request.last(), Some(&REQUEST_END));
        assert!(String::from_utf8_lossy(body).contains("a%3Bb%25c%1E%1B[201~%0Drm -rf x"));
        let request = encode_request(2, &Query::Read(PathBuf::from("/tmp/a\\tb")));
        assert!(String::from_utf8_lossy(&request).contains("/tmp/a%5Ctb"), "no escapes for bash");
    }
}
