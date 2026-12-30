// Copyright (C) 2026 Paul Hampson
//
// This program is free software: you can redistribute it and/or modify it under
// the terms of the GNU General Public License version 3 as  published by the
// Free Software Foundation.
//
// This program is distributed in the hope that it will be useful, but WITHOUT
// ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS
// FOR A PARTICULAR PURPOSE.  See the GNU General Public License for more
// details.
//
// You should have received a copy of the GNU General Public License along with
// this program.  If not, see <https://www.gnu.org/licenses/>.

//! Runs the coaster's tasks on a clock that the program moves.

use embassy_time::{Duration, Instant, MockDriver};
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll, Wake, Waker};

/// The shortest wait in any task is a whole number of these.
const STEP: Duration = Duration::from_millis(1);

/// Far more than the tasks need at any one moment.
const MAX_POLLS: usize = 1_000_000;

struct Ready(AtomicBool);

impl Wake for Ready {
    fn wake(self: Arc<Self>) {
        self.0.store(true, Ordering::Relaxed);
    }
}

struct Task {
    name: &'static str,
    future: Pin<Box<dyn Future<Output = ()>>>,
    ready: Arc<Ready>,
    waker: Waker,
}

impl Task {
    fn new(name: &'static str, future: Pin<Box<dyn Future<Output = ()>>>) -> Self {
        let ready = Arc::new(Ready(AtomicBool::new(true)));
        let waker = ready.clone().into();
        Self {
            name,
            future,
            ready,
            waker,
        }
    }
}

/// When a task last ran. Shared with the command that reports it.
pub type LastRuns = std::rc::Rc<std::cell::RefCell<Vec<(&'static str, Instant)>>>;

pub struct Scheduler {
    /// Highest priority first
    tasks: Vec<Task>,
    pub last_runs: LastRuns,
    /// Called around every poll, with true before it
    around_poll: fn(bool),
}

impl Scheduler {
    pub fn new(around_poll: fn(bool)) -> Self {
        Self {
            tasks: Vec::new(),
            last_runs: LastRuns::default(),
            around_poll,
        }
    }

    pub fn spawn(&mut self, name: &'static str, task: impl Future<Output = ()> + 'static) {
        self.last_runs.borrow_mut().push((name, Instant::now()));
        self.tasks.push(Task::new(name, Box::pin(task)));
    }

    /// Runs the tasks until all of them wait. As on the coaster, the one with the highest priority goes first.
    fn run_ready(&mut self) {
        for _ in 0..MAX_POLLS {
            let ready = |task: &Task| task.ready.0.swap(false, Ordering::Relaxed);
            let Some(index) = self.tasks.iter().position(ready) else {
                return;
            };
            self.last_runs.borrow_mut()[index].1 = Instant::now();
            let task = &mut self.tasks[index];
            let mut context = Context::from_waker(&task.waker);
            (self.around_poll)(true);
            let poll = task.future.as_mut().poll(&mut context);
            (self.around_poll)(false);
            assert!(poll.is_pending(), "the {} task ended", task.name);
        }
        panic!("the tasks never wait");
    }

    /// Runs the tasks while `future` runs. This is the only time that the clock moves.
    pub fn run_until<T>(&mut self, future: impl Future<Output = T>) -> T {
        let mut future = std::pin::pin!(future);
        let ready = Arc::new(Ready(AtomicBool::new(true)));
        let waker = ready.clone().into();
        loop {
            self.run_ready();
            if ready.0.swap(false, Ordering::Relaxed) {
                if let Poll::Ready(output) = future.as_mut().poll(&mut Context::from_waker(&waker))
                {
                    self.run_ready();
                    return output;
                }
                continue;
            }
            MockDriver::get().advance(STEP);
        }
    }
}
