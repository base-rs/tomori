// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The audio callback allocates nothing, to play an ambience or to place voices, counted with an allocator that
//! counts on the thread that asks it to. A test target of its own, since an allocator is its whole binary's; each test
//! counts on its own thread only, so the tests run beside each other. See `design/spatial-audio.md`.
mod ambience;
mod support;
mod voice;

#[global_allocator]
static ALLOCATOR: support::Counting = support::Counting;
