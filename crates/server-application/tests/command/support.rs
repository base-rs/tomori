// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! What the command suite's tests share: the executable they run.

/// The `tomori-server` executable, Tomori's own server program, as Cargo built it for these tests.
pub const SERVER: &str = env!("CARGO_BIN_EXE_tomori-server");
