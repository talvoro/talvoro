//! Work a request starts but does not wait for, such as sending a password reset email, so that
//! the response time does not depend on whether the account exists.
//!
//! [`BackgroundTasks`] counts the tasks it spawned. [`BackgroundTasks::idle`] completes when none
//! is running: graceful shutdown waits for it, and so do tests, instead of sleeping.

use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use tokio::sync::Notify;

#[derive(Debug, Default)]
struct Inner {
    running: AtomicUsize,
    finished: Notify,
}

/// Tracks spawned tasks. Clones share the same count.
#[derive(Debug, Clone, Default)]
pub struct BackgroundTasks {
    inner: Arc<Inner>,
}

/// Decrements the count when the task ends, even by a panic.
struct Running(Arc<Inner>);

impl Drop for Running {
    fn drop(&mut self) {
        if self.0.running.fetch_sub(1, Ordering::SeqCst) == 1 {
            self.0.finished.notify_waiters();
        }
    }
}

impl BackgroundTasks {
    pub fn new() -> Self {
        Self::default()
    }

    /// Runs `task` on the Tokio runtime and counts it until it ends.
    pub fn spawn(&self, task: impl Future<Output = ()> + Send + 'static) {
        self.inner.running.fetch_add(1, Ordering::SeqCst);
        let running = Running(self.inner.clone());
        tokio::spawn(async move {
            let _running = running;
            task.await;
        });
    }

    /// How many tasks are running.
    pub fn running(&self) -> usize {
        self.inner.running.load(Ordering::SeqCst)
    }

    /// Completes once no task is running.
    pub async fn idle(&self) {
        loop {
            let finished = self.inner.finished.notified();
            tokio::pin!(finished);
            // Registers interest before checking, so a task that ends in between still wakes us.
            finished.as_mut().enable();
            if self.running() == 0 {
                return;
            }
            finished.await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn idle_waits_for_every_spawned_task() {
        let tasks = BackgroundTasks::new();
        tasks.idle().await;
        let (release, released) = tokio::sync::oneshot::channel::<()>();
        let done = Arc::new(AtomicUsize::new(0));
        let counter = done.clone();
        tasks.spawn(async move {
            released.await.unwrap();
            counter.fetch_add(1, Ordering::SeqCst);
        });
        assert_eq!(tasks.running(), 1);
        release.send(()).unwrap();
        tasks.idle().await;
        assert_eq!(done.load(Ordering::SeqCst), 1);
        assert_eq!(tasks.running(), 0);
    }

    #[tokio::test]
    async fn a_panicking_task_still_counts_as_finished() {
        let tasks = BackgroundTasks::new();
        tasks.spawn(async { panic!("task failed") });
        tasks.idle().await;
        assert_eq!(tasks.running(), 0);
    }
}
