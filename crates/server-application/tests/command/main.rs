// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The `tomori-server` executable, run as a separate process: its command line, the environments it agrees on with
//! Tomori's own clients, and the speech libraries it links.
pub mod support;

mod apps;
mod executable;
mod speech;
