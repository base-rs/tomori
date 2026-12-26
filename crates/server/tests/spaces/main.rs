// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! Spaces through the whole server: their connections, content, environments and their server sides, instructions,
//! limits, listing, persistence, titles, workspaces and speech. See `design/spaces.md`.
#[path = "../support/mod.rs"]
pub mod shared;
pub mod support;

mod connection;
mod content;
mod counts;
mod deletion;
mod environment_panels;
mod environment_versions;
mod environments;
mod hub;
mod instructions;
mod limits;
mod listing;
mod persistence;
mod server_sides;
// Its fake engines implement the speech crate's traits, which only the `speech` feature builds.
#[cfg(feature = "speech")]
mod speech;
mod titles;
mod workspaces;
