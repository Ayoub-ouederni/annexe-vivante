//! The outer layers of an .xlsx file: a ZIP archive holding XML parts.

mod archive;
mod inflate;
pub mod xml;

#[cfg(feature = "tools")]
pub use archive::pack_small;
pub use archive::{crc32, pack, Archive};
pub use inflate::inflate;
