// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! What the server's test suites share: every log record of the test process, a state directory of a test's own, the
//! canonical temporary directory, the token Tomori's tools were registered with, and a device's side of a pairing. Each
//! suite declares this module `pub`, from `tests/support/mod.rs`, so that a helper it does not use is not dead code.
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use tomori_server::fake::FakeBackend;
use tomori_server::test_support::eventually;

pub mod pairing;

/// Every log record of this test process: its level, its target and what it says.
struct Recorder(Mutex<Vec<(log::Level, String, String)>>);

impl log::Log for Recorder {
    fn enabled(&self, _: &log::Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &log::Record<'_>) {
        self.0.lock().unwrap().push((
            record.level(),
            record.target().to_owned(),
            record.args().to_string(),
        ));
    }

    fn flush(&self) {}
}

static LOG: Recorder = Recorder(Mutex::new(Vec::new()));

/// Every record logged so far, recording at every level from the first call on.
fn records() -> Vec<(log::Level, String, String)> {
    static RECORDING: std::sync::Once = std::sync::Once::new();
    RECORDING.call_once(|| {
        log::set_logger(&LOG).expect("only this recorder logs here");
        log::set_max_level(log::LevelFilter::Trace);
    });
    log::Log::flush(&LOG);
    assert!(log::Log::enabled(&LOG, &log::Metadata::builder().build()));
    LOG.0.lock().unwrap().clone()
}

/// Everything logged so far, recording at every level from the first call on.
pub fn logged() -> Vec<String> {
    records().into_iter().map(|(_, _, text)| text).collect()
}

/// Everything logged so far, each record after its level and target, as `INFO tomori_server::hub: text`, recording at every level from the first call on.
pub fn logged_with_targets() -> Vec<String> {
    records()
        .into_iter()
        .map(|(level, target, text)| format!("{level} {target}: {text}"))
        .collect()
}

/// A state directory of its own, removed when dropped.
pub struct State(pub PathBuf);

impl State {
    /// A state directory named for `name`, not yet made, apart from every other in this process.
    pub fn new(name: &str) -> Self {
        static MADE: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "tomori-test-{name}-{}-{}",
            std::process::id(),
            MADE.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        Self(path)
    }
}

impl Drop for State {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The canonical form of `/tmp`, which spaces run in, as the server names it: on macOS, `/tmp` is a link to `/private/tmp`.
pub fn tmp() -> String {
    std::fs::canonicalize("/tmp")
        .expect("the temporary directory exists")
        .to_string_lossy()
        .into_owned()
}

/// The bearer token Tomori's tools were first registered with on `backend`.
pub fn token(backend: &FakeBackend) -> String {
    let registered = eventually(|| backend.tools().into_iter().find_map(|(_, server)| server));
    let (_, value) = &registered.headers[0];
    value.strip_prefix("Bearer ").unwrap().to_owned()
}
