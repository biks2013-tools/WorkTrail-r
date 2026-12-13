//! Work away from the thread that draws. Upstream's views awaited the command line in Swift tasks; here a view
//! model's methods are plain blocking functions, and a `Worker` runs them one after the other on a thread of its
//! own, so the caller never waits and two changes of one window never interleave. No async runtime (design 3.3).

use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;

type Job = Box<dyn FnOnce() + Send>;

pub struct Worker {
    jobs: Mutex<Option<Sender<Job>>>,
    thread: Mutex<Option<JoinHandle<()>>>,
    waiting: Arc<(Mutex<usize>, Condvar)>,
}

impl Worker {
    pub fn new(name: &str) -> Worker {
        let (jobs, taken) = channel::<Job>();
        let waiting = Arc::new((Mutex::new(0usize), Condvar::new()));
        let counted = waiting.clone();
        let thread = std::thread::Builder::new()
            .name(name.to_string())
            .spawn(move || {
                for job in taken {
                    // A job that panics must not stop the ones after it, nor leave `idle` waiting for ever.
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
                    let (count, changed) = &*counted;
                    *count.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) -= 1;
                    changed.notify_all();
                }
            })
            .expect("a thread can be started");
        Worker { jobs: Mutex::new(Some(jobs)), thread: Mutex::new(Some(thread)), waiting }
    }

    /// Runs the job after the ones given before it. After `stop` a job is dropped.
    pub fn run(&self, job: impl FnOnce() + Send + 'static) {
        let jobs = self.jobs.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(jobs) = jobs.as_ref() {
            *self.waiting.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) += 1;
            if jobs.send(Box::new(job)).is_err() {
                *self.waiting.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) -= 1;
            }
        }
    }

    /// Waits until every job given so far is done (for tests and for closing).
    pub fn idle(&self) {
        let (count, changed) = &*self.waiting;
        let mut left = count.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        while *left > 0 {
            left = changed.wait(left).unwrap_or_else(|poisoned| poisoned.into_inner());
        }
    }

    /// Finishes the jobs given and ends the thread.
    pub fn stop(&self) {
        self.jobs.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take();
        if let Some(thread) = self.thread.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jobs_run_in_the_order_given_and_a_panic_stops_nothing() {
        let worker = Worker::new("test");
        let seen = Arc::new(Mutex::new(Vec::new()));
        for n in 0..20 {
            let seen = seen.clone();
            worker.run(move || {
                if n == 7 {
                    panic!("one job fails");
                }
                seen.lock().unwrap().push(n);
            });
        }
        worker.idle();
        assert_eq!(*seen.lock().unwrap(), (0..20).filter(|n| *n != 7).collect::<Vec<_>>());
        worker.stop();
        worker.run(|| panic!("never run"));
        worker.idle();
    }
}
