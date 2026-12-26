// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! What the spaces suite's tests share: a scratch directory of a test's own, and waiting for held creations.
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use tomori_server::fake::FakeBackend;
use tomori_server::test_support::TIMEOUT;

/// A directory removed when dropped.
pub struct Scratch(pub PathBuf);

impl Scratch {
    /// A directory named for `name`, apart from every other in this process, made now, in its canonical form.
    pub fn new(name: &str) -> Self {
        static MADE: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "tomori-scratch-{name}-{}-{}",
            std::process::id(),
            MADE.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path.canonicalize().unwrap())
    }

    /// The directory `relative` beneath it, made now.
    pub fn directory(&self, relative: &str) -> PathBuf {
        let path = self.0.join(relative);
        std::fs::create_dir_all(&path).unwrap();
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Wait until `backend` has `count` sessions whose creation is held.
pub fn wait_creating(backend: &FakeBackend, count: u64) {
    let deadline = std::time::Instant::now() + TIMEOUT;
    while backend.creating() != count {
        assert!(
            std::time::Instant::now() < deadline,
            "creation never started"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}
