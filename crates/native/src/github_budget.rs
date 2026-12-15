//! The GitHub budget, as ArtCraft Launcher's (MIT OR Apache-2.0, see ATTRIBUTION.md;
//! its `docs/github-budget.md`): the most GitHub API requests this launcher makes in an hour,
//! below GitHub's own limit (60 an hour for every machine on the same internet address, a "not
//! changed" answer included).
//!
//! - 30 requests in any hour, counted on disk, so quitting and starting again doesn't refill it.
//! - It also stops 10 short of what GitHub says is left, so other machines on the network keep
//!   some.
//! - When few are left, the person's own actions go first, then installed apps, then apps not
//!   installed, then everything else (the launcher's own release, announcements).

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

/// Requests an hour.
pub const LIMIT: usize = 30;
const HOUR: i64 = 60 * 60;
/// Requests left to the rest of the network: stop this many short of GitHub's own count.
const NETWORK_RESERVE: i64 = 10;

/// Who a request is for, most urgent first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Priority {
    /// Something the person asked for just now (Check now, Choose version).
    User,
    /// An app that is installed.
    Installed,
    /// An app that isn't installed.
    NotInstalled,
    /// The app list, the launcher's own release, announcements.
    Background,
}

/// Requests kept back for more urgent ones.
fn held_back(priority: Priority) -> i64 {
    match priority {
        Priority::User => 0,
        Priority::Installed => 2,
        Priority::NotInstalled => 4,
        Priority::Background => 6,
    }
}

#[derive(Default, Serialize, Deserialize)]
struct State {
    /// When each request of the last hour was made (Unix seconds), oldest first.
    asked: Vec<i64>,
    /// GitHub's own count from its last answer: requests left, and when they refill.
    github: Option<(i64, i64)>,
}

pub struct GitHubBudget {
    limit: usize,
    /// Where the last hour is kept; `None` keeps it in memory only (tests).
    path: Option<PathBuf>,
    state: Mutex<State>,
}

impl GitHubBudget {
    pub fn in_memory(limit: usize) -> Self {
        Self { limit, path: None, state: Mutex::new(State::default()) }
    }

    /// The budget kept in `path`; an unreadable file starts afresh.
    pub fn load(path: PathBuf, limit: usize) -> Self {
        let state = std::fs::read(&path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
        Self { limit, path: Some(path), state: Mutex::new(state) }
    }

    /// Takes one request for `priority` at `now`, or says when the next one is free.
    pub fn take(&self, priority: Priority, now: i64) -> Result<(), i64> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        // A clock set back can't keep requests in the window for longer than an hour.
        state.asked.retain(|at| *at > now - HOUR && *at <= now);
        if let Some(until) = self.wait(&state, priority, now) {
            return Err(until);
        }
        state.asked.push(now);
        // Counted against GitHub's count at once: requests on other threads haven't answered yet.
        if let Some((remaining, reset)) = state.github.filter(|(_, reset)| *reset > now && *reset - now <= HOUR) {
            state.github = Some((remaining - 1, reset));
        }
        self.save(&state);
        Ok(())
    }

    /// When a request of `priority` could go, or `None` when one may go now.
    pub fn next_free(&self, priority: Priority, now: i64) -> Option<i64> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.asked.retain(|at| *at > now - HOUR && *at <= now);
        self.wait(&state, priority, now)
    }

    fn wait(&self, state: &State, priority: Priority, now: i64) -> Option<i64> {
        let network = state.github.filter(|(_, reset)| *reset > now && *reset - now <= HOUR);
        let own = self.limit as i64 - state.asked.len() as i64;
        let left = network.map_or(own, |(remaining, _)| own.min(remaining - NETWORK_RESERVE));
        let needed = held_back(priority) + 1;
        if left >= needed {
            return None;
        }
        // Free once enough of this hour's requests have aged out, and GitHub's count has refilled
        // if that is what stands in the way.
        let expiring = usize::try_from(needed - own).unwrap_or(0);
        let own_free = if expiring == 0 { now } else { state.asked.get(expiring - 1).map_or(now, |at| at + HOUR) };
        let network_free = network.filter(|(remaining, _)| remaining - NETWORK_RESERVE < needed).map_or(now, |(_, reset)| reset);
        Some(own_free.max(network_free).max(now + 1))
    }

    /// Notes GitHub's own count from an answer's `X-RateLimit-Remaining` and `X-RateLimit-Reset`.
    /// Within one window the lowest count stands; a later window replaces it.
    pub fn observe(&self, remaining: Option<i64>, reset: Option<i64>, now: i64) {
        let (Some(remaining), Some(reset)) = (remaining, reset) else { return };
        let reset = reset.min(now + HOUR);
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.github = match state.github {
            Some((known, window)) if window > now && reset == window => Some((known.min(remaining), window)),
            Some((known, window)) if window > now && reset < window => Some((known, window)),
            _ => Some((remaining, reset)),
        };
        self.save(&state);
    }

    fn save(&self, state: &State) {
        let Some(path) = &self.path else { return };
        if let Ok(bytes) = serde_json::to_vec(state) {
            let _ = crate::util::write_atomic(path, &bytes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;

    #[test]
    fn thirty_an_hour_with_room_kept_for_the_person() {
        let b = GitHubBudget::in_memory(LIMIT);
        // Background requests stop with 6 left for more urgent ones.
        let mut background = 0;
        while b.take(Priority::Background, NOW).is_ok() {
            background += 1;
        }
        assert_eq!(background, LIMIT - 6);
        assert!(b.take(Priority::NotInstalled, NOW).is_ok() && b.take(Priority::NotInstalled, NOW).is_ok());
        assert!(b.take(Priority::NotInstalled, NOW).is_err());
        assert!(b.take(Priority::Installed, NOW).is_ok() && b.take(Priority::Installed, NOW).is_ok());
        assert!(b.take(Priority::Installed, NOW).is_err());
        assert!(b.take(Priority::User, NOW).is_ok() && b.take(Priority::User, NOW).is_ok());
        let until = b.take(Priority::User, NOW).unwrap_err();
        assert_eq!(until, NOW + HOUR, "the first request of the hour ages out after an hour");
        assert!(b.take(Priority::User, NOW + HOUR + 1).is_ok());
    }

    #[test]
    fn stops_ten_short_of_what_github_says_is_left() {
        let b = GitHubBudget::in_memory(LIMIT);
        b.observe(Some(12), Some(NOW + 600), NOW);
        assert!(b.take(Priority::User, NOW).is_ok(), "12 left, 10 kept: one for the person");
        assert!(b.take(Priority::User, NOW).is_ok());
        assert_eq!(b.take(Priority::User, NOW), Err(NOW + 600), "free when GitHub refills");
    }

    #[test]
    fn the_count_survives_a_restart() {
        let dir = std::env::temp_dir().join(format!("bc-budget-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("github-budget.json");
        let b = GitHubBudget::load(path.clone(), LIMIT);
        for _ in 0..10 {
            b.take(Priority::Background, NOW).unwrap();
        }
        let again = GitHubBudget::load(path, LIMIT);
        let mut more = 0;
        while again.take(Priority::Background, NOW).is_ok() {
            more += 1;
        }
        assert_eq!(more, LIMIT - 6 - 10);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
