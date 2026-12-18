//! Cross-job server lock and lifecycle guards for long-running background operations (world
//! recreate/import, server version install, modpack install/remove).
//!
//! Only one destructive job runs per server at a time, across all job types. Dropping a
//! [`JobGuard`] without calling [`JobGuard::complete`] always releases the lock and invokes its
//! failure callback, so early errors, panics, or timeouts cannot leave a server stuck "running".

use parking_lot::Mutex;
use std::{
    collections::HashMap,
    sync::LazyLock,
    time::{Duration, Instant},
};

/// Maximum duration any background job may run before being timed out.
pub const JOB_TIMEOUT: Duration = Duration::from_secs(30 * 60);
/// Hard cap after which a lock entry is treated as stale even if something leaked it.
const STALE_LOCK: Duration = Duration::from_secs(60 * 60);

struct Active {
    kind: &'static str,
    started: Instant,
}

static ACTIVE: LazyLock<Mutex<HashMap<uuid::Uuid, Active>>> = LazyLock::new(Default::default);

pub struct JobGuard {
    server: uuid::Uuid,
    on_abort: Option<Box<dyn FnOnce(String) + Send>>,
    completed: bool,
}

impl JobGuard {
    /// Attaches a callback invoked with an error message if this guard is dropped before
    /// [`Self::complete`] is called (early return, panic, or task cancellation).
    pub fn on_abort(mut self, f: impl FnOnce(String) + Send + 'static) -> Self {
        self.on_abort = Some(Box::new(f));
        self
    }

    /// Marks the job finished cleanly and releases the per-server lock.
    pub fn complete(mut self) {
        self.completed = true;
        self.on_abort = None;
        ACTIVE.lock().remove(&self.server);
    }
}

impl Drop for JobGuard {
    fn drop(&mut self) {
        if !self.completed {
            ACTIVE.lock().remove(&self.server);
            if let Some(f) = self.on_abort.take() {
                f("the job ended unexpectedly".into());
            }
        }
    }
}

/// Acquires the exclusive per-server job lock for `kind` (`world`, `version`, `modpack`).
pub fn acquire(server: uuid::Uuid, kind: &'static str) -> anyhow::Result<JobGuard> {
    let mut map = ACTIVE.lock();
    if let Some(active) = map.get(&server) {
        if active.started.elapsed() < STALE_LOCK {
            anyhow::bail!("another {} job is running on this server", active.kind);
        }
        map.remove(&server);
    }
    map.insert(server, Active { kind, started: Instant::now() });
    Ok(JobGuard { server, on_abort: None, completed: false })
}

/// Whether any job is currently holding the lock for `server`.
pub fn is_busy(server: uuid::Uuid) -> bool {
    ACTIVE.lock().get(&server).is_some_and(|a| a.started.elapsed() < STALE_LOCK)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_releases_and_aborts_on_drop() {
        let s = uuid::Uuid::new_v4();
        let aborted = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        {
            let flag = aborted.clone();
            let _g = acquire(s, "world").unwrap().on_abort(move |_| {
                flag.store(true, std::sync::atomic::Ordering::SeqCst);
            });
            assert!(is_busy(s));
            // cross-type lock blocks version/modpack jobs on the same server
            assert!(acquire(s, "version").is_err());
        }
        assert!(aborted.load(std::sync::atomic::Ordering::SeqCst));
        assert!(!is_busy(s));
        // can acquire again and complete cleanly without triggering abort
        let aborted2 = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag2 = aborted2.clone();
        let g = acquire(s, "modpack").unwrap().on_abort(move |_| {
            flag2.store(true, std::sync::atomic::Ordering::SeqCst);
        });
        g.complete();
        assert!(!aborted2.load(std::sync::atomic::Ordering::SeqCst));
        assert!(!is_busy(s));
    }
}
