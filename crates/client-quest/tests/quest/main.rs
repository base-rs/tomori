// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The headset and desktop application: the `tomori` executable's command line and modes, and what it draws at home in
//! the farmyard and on the Tomori wall.
pub mod support;

// Only its tests start processes, each through its `SPAWN` lock, so that no other test's child holds open a program it
// writes for one to run.
mod command;
mod home;
mod tomori_wall;
