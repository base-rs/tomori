// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! Tomori's MCP endpoint and the tools a space's agent calls through it. See `design/mcp.md`.
#[path = "../support/mod.rs"]
pub mod shared;
pub mod support;

mod agent;
mod colours;
mod context;
mod endpoint;
mod inspect;
mod named_wall;
mod naming;
mod pairing;
mod panels;
mod timers;
mod walls;
mod workers;
