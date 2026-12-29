//! Reads an .xlsx schedule and says who is due what.
//!
//! The same code runs in three places: inside the Soroban contract, which decides; in the
//! browser, which shows the reader what the contract will say; and in the tests, which
//! compare it with real spreadsheets.
//!
//! ```text
//! file ─► package (ZIP, DEFLATE, XML) ─► workbook (cells) ─► schedule (checked)
//!                                                              ├─► plan          what to pay
//!                                                              ├─► fingerprints  who must sign
//!                                                              └─► snapshot      what changed
//! ```

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;
#[cfg(test)]
extern crate std;

pub mod address;
pub mod changes;
pub mod codec;
pub mod fingerprint;
pub mod formula;
pub mod limits;
pub mod number;
pub mod package;
pub mod people;
pub mod program;
pub mod refusal;
pub mod schedule;
pub mod value;
pub mod workbook;

pub use changes::{Change, Changes, Snapshot};
pub use people::{concerned, in_turn, Party};
pub use refusal::{Reason, Refusal};
pub use schedule::{DueProblem, Dues, Plan, Schedule, DECIMALS};
