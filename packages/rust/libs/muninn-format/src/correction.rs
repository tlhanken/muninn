//! How a correction is told apart from a change.

use sha2::{Digest, Sha256};

/// The ID of a fact that a person wrote in the place of another: worked out
/// from where the words were said, the old ID and the words. So the page alone
/// shows that it is a correction, and no other fact can pass for one.
pub fn correction_id(place: &str, old: &str, text: &str) -> String {
    let digest = Sha256::digest(format!("{place}|{old}|{}", text.trim()).as_bytes());
    let digest: String = digest.iter().take(5).map(|b| format!("{b:02x}")).collect();
    format!("f_{digest}")
}
