// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! Admission to the server: pairing a device, the window it is open in, visitors knocking, and roles. What pairing
//! writes where others may read it is checked by `tests/pairing_output.rs`, in a binary of its own. See
//! `design/security.md`.
#[path = "../support/mod.rs"]
pub mod shared;
pub mod support;

mod knocking;
mod owners;
mod security;
mod window;
