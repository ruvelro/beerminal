//! Safe handling of pasted text.

mod encode;
mod risk;

pub use encode::encode_paste;
pub use risk::{paste_risk, PasteRisk};
