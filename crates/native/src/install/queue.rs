//! One system installer at a time, as ArtCraft Launcher's `queue.rs` (MIT OR Apache-2.0, see
//! ATTRIBUTION.md). apt, dnf, pacman and the Windows Installer each hold a system-wide lock: an
//! install started while another runs fails. Jobs wait their turn here instead. Jobs waiting for
//! the same command go into one call (`pacman -U a.pkg.tar.zst b.pkg.tar.zst`), so the password
//! is asked for once; every job of that call gets its result.

use std::sync::mpsc::{Sender, channel};
use std::sync::{Condvar, Mutex, PoisonError};

/// One job waiting: the command it needs, its target (a package file or name), and where its
/// result goes.
struct Waiting {
    command: Vec<String>,
    target: String,
    reply: Sender<Result<(), String>>,
}

#[derive(Default)]
struct State {
    waiting: Vec<Waiting>,
    /// A job is running the installer now.
    busy: bool,
}

pub struct Queue {
    state: Mutex<State>,
    free: Condvar,
}

impl Queue {
    pub const fn new() -> Self {
        Self { state: Mutex::new(State { waiting: Vec::new(), busy: false }), free: Condvar::new() }
    }

    /// Runs `command target` with `run(command, targets)` in turn, batched with the other jobs
    /// waiting for the same command. `run` returns one result for the whole call.
    pub fn batched(&self, command: &[&str], target: &str, run: &(dyn Fn(&[String], &[String]) -> Result<(), String> + Sync)) -> Result<(), String> {
        let (tx, rx) = channel();
        let command: Vec<String> = command.iter().map(|s| (*s).to_string()).collect();
        {
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            state.waiting.push(Waiting { command, target: target.to_string(), reply: tx });
            if state.busy {
                crate::log::line(format!("queue: {target} waits for the system installer"));
            }
        }
        loop {
            // A result already given (another job's call covered this one).
            if let Ok(result) = rx.try_recv() {
                return result;
            }
            let batch = {
                let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
                while state.busy {
                    if let Ok(result) = rx.try_recv() {
                        return result;
                    }
                    state = self.free.wait(state).unwrap_or_else(PoisonError::into_inner);
                }
                if let Ok(result) = rx.try_recv() {
                    return result;
                }
                // This job's turn: it takes every waiting job with its own command.
                let Some(mine) = state.waiting.iter().find(|w| w.target == target).map(|w| w.command.clone()) else {
                    continue;
                };
                let (batch, rest): (Vec<Waiting>, Vec<Waiting>) = std::mem::take(&mut state.waiting).into_iter().partition(|w| w.command == mine);
                state.waiting = rest;
                state.busy = true;
                batch
            };
            let targets: Vec<String> = batch.iter().map(|w| w.target.clone()).collect();
            if targets.len() > 1 {
                crate::log::line(format!("queue: {} installs together, one password prompt: {}", targets.len(), targets.join(", ")));
            }
            let result = run(&batch[0].command, &targets);
            let shared = match &result {
                Err(e) if targets.len() > 1 => Err(format!("{e} (while handling {} apps together; try them one at a time)", targets.len())),
                other => other.clone(),
            };
            for w in batch {
                let _ = w.reply.send(shared.clone());
            }
            {
                let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
                state.busy = false;
            }
            self.free.notify_all();
        }
    }

    /// Runs `work` alone, in turn with every other system installer job (an installer program,
    /// a Windows Installer package, an administrator step).
    pub fn alone<T>(&self, work: impl FnOnce() -> T) -> T {
        {
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            if state.busy {
                crate::log::line("queue: waiting for the system installer");
            }
            while state.busy {
                state = self.free.wait(state).unwrap_or_else(PoisonError::into_inner);
            }
            state.busy = true;
        }
        let out = work();
        {
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            state.busy = false;
        }
        self.free.notify_all();
        out
    }
}

impl Default for Queue {
    fn default() -> Self {
        Self::new()
    }
}

/// The system installer's queue, shared by every install in this program.
pub static INSTALLER: Queue = Queue::new();

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    #[test]
    fn jobs_waiting_for_one_command_share_one_call() {
        let queue = Arc::new(Queue::new());
        let calls = Arc::new(Mutex::new(Vec::<Vec<String>>::new()));
        let running = Arc::new(AtomicUsize::new(0));
        let most = Arc::new(AtomicUsize::new(0));
        // Hold the installer, so three jobs queue up behind it.
        let first = {
            let (queue, calls, running, most) = (queue.clone(), calls.clone(), running.clone(), most.clone());
            std::thread::spawn(move || {
                queue.batched(&["pacman", "-U"], "first", &move |_, targets| {
                    let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                    most.fetch_max(now, Ordering::SeqCst);
                    calls.lock().unwrap().push(targets.to_vec());
                    std::thread::sleep(Duration::from_millis(300));
                    running.fetch_sub(1, Ordering::SeqCst);
                    Ok(())
                })
            })
        };
        std::thread::sleep(Duration::from_millis(80));
        let later: Vec<_> = ["a", "b", "c"]
            .into_iter()
            .map(|t| {
                let (queue, calls, running, most) = (queue.clone(), calls.clone(), running.clone(), most.clone());
                std::thread::spawn(move || {
                    queue.batched(&["pacman", "-U"], t, &move |_, targets| {
                        let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                        most.fetch_max(now, Ordering::SeqCst);
                        calls.lock().unwrap().push(targets.to_vec());
                        running.fetch_sub(1, Ordering::SeqCst);
                        Ok(())
                    })
                })
            })
            .collect();
        assert_eq!(first.join().unwrap(), Ok(()));
        for h in later {
            assert_eq!(h.join().unwrap(), Ok(()));
        }
        let calls = calls.lock().unwrap();
        assert_eq!(calls.len(), 2, "one call for the first job, one for the three waiting: {calls:?}");
        let mut together = calls[1].clone();
        together.sort();
        assert_eq!(together, ["a", "b", "c"]);
        assert_eq!(most.load(Ordering::SeqCst), 1, "never two installer calls at once");
    }

    #[test]
    fn a_shared_failure_reaches_every_job_and_says_so() {
        let queue = Arc::new(Queue::new());
        let blocker = {
            let queue = queue.clone();
            std::thread::spawn(move || queue.alone(|| std::thread::sleep(Duration::from_millis(200))))
        };
        std::thread::sleep(Duration::from_millis(50));
        let jobs: Vec<_> = ["x", "y"]
            .into_iter()
            .map(|t| {
                let queue = queue.clone();
                std::thread::spawn(move || queue.batched(&["apt-get", "install"], t, &|_, _| Err("error 100".into())))
            })
            .collect();
        blocker.join().unwrap();
        for h in jobs {
            let e = h.join().unwrap().unwrap_err();
            assert!(e.starts_with("error 100 (while handling 2 apps together"), "{e}");
        }
    }

    #[test]
    fn different_commands_take_turns() {
        let queue = Arc::new(Queue::new());
        let order = Arc::new(Mutex::new(Vec::new()));
        let handles: Vec<_> = [("pacman", "p"), ("msiexec", "m")]
            .into_iter()
            .map(|(cmd, t)| {
                let (queue, order) = (queue.clone(), order.clone());
                std::thread::spawn(move || {
                    queue.batched(&[cmd], t, &move |_, targets| {
                        order.lock().unwrap().push(targets.join(","));
                        std::thread::sleep(Duration::from_millis(50));
                        Ok(())
                    })
                })
            })
            .collect();
        for h in handles {
            assert_eq!(h.join().unwrap(), Ok(()));
        }
        assert_eq!(order.lock().unwrap().len(), 2);
    }
}
