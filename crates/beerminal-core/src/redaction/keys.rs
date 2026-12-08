//! Removal of private key blocks.

use super::MASK;

const BEGIN: &str = "-----BEGIN ";
const END: &str = "-----END ";
const DASHES: &str = "-----";
const KIND: &str = "PRIVATE KEY";

/// Replaces private key blocks (PEM, OpenSSH, PGP), which span several lines.
/// A block whose end is missing is masked up to the end of the text.
pub(super) fn redact_private_keys(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(BEGIN) {
        let label_start = start + BEGIN.len();
        let label_len = rest[label_start..].find(DASHES);
        let label = label_len.map(|len| &rest[label_start..label_start + len]);
        let Some(label) = label.filter(|label| label.contains(KIND) && !label.contains('\n'))
        else {
            output.push_str(&rest[..label_start]);
            rest = &rest[label_start..];
            continue;
        };
        let body_start = label_start + label.len() + DASHES.len();
        output.push_str(&rest[..start]);
        output.push_str(MASK);
        rest = &rest[body_start + block_end(&rest[body_start..])..];
    }
    output.push_str(rest);
    output
}

/// Where the block that `body` continues ends: after its `-----END …-----` line.
fn block_end(body: &str) -> usize {
    let Some(end) = body.find(END) else {
        return body.len();
    };
    let closing = end + END.len();
    body[closing..].find(DASHES).map_or(body.len(), |dashes| closing + dashes + DASHES.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_blocks_of_every_kind_are_masked() {
        for label in
            ["RSA PRIVATE KEY", "OPENSSH PRIVATE KEY", "PRIVATE KEY", "PGP PRIVATE KEY BLOCK"]
        {
            let text =
                format!("antes\n-----BEGIN {label}-----\nabc\ndef\n-----END {label}-----\ndespués");
            assert_eq!(redact_private_keys(&text), "antes\n[REDACTED]\ndespués", "{label}");
        }
    }

    #[test]
    fn an_unfinished_block_is_masked_to_the_end() {
        assert_eq!(redact_private_keys("x -----BEGIN RSA PRIVATE KEY-----\nabc"), "x [REDACTED]");
    }

    #[test]
    fn public_material_is_left_alone() {
        let text = "-----BEGIN CERTIFICATE-----\nabc\n-----END CERTIFICATE-----";
        assert_eq!(redact_private_keys(text), text);
        assert_eq!(redact_private_keys("-----BEGIN sin cerrar"), "-----BEGIN sin cerrar");
    }
}
