//! What the page asks the engine.
//!
//! The page runs the very code of the contract, compiled for the browser. So what it shows
//! before a transaction is what the contract will answer, and most of the page still works
//! when the network does not.

#![cfg_attr(target_arch = "wasm32", no_std)]
extern crate alloc;

pub mod edit;
pub mod explain;
mod json;
#[cfg(feature = "old")]
pub mod old;
pub mod view;
#[cfg(target_arch = "wasm32")]
mod wasm;

pub use json::Json;

/// SHA-256, as in the contract.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    Sha256::digest(data).into()
}
