//! Port of app/Sources/WorktreeKit/Assistant.swift: `TaskHealth`.

use jiff::Timestamp;

/// How a task of the assistant that is in progress looks from outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskHealth {
    /// Something came from it lately.
    Working,
    /// It asked for the user's yes and waits: silence is expected.
    Waiting,
    /// Nothing came from it for this long: it may be stuck.
    Quiet { seconds: i64 },
}

impl TaskHealth {
    /// After this long (seconds) without a sign of life a task is shown as possibly stuck (the user's decision,
    /// 2026-12-07, P-191).
    pub const QUIET_AFTER: f64 = 120.0;

    /// The health with the usual `QUIET_AFTER`.
    pub fn of(last_sign: Timestamp, waits_for_approval: bool, now: Timestamp) -> TaskHealth {
        Self::of_with(last_sign, waits_for_approval, now, Self::QUIET_AFTER)
    }

    /// The same with another limit (seconds).
    pub fn of_with(
        last_sign: Timestamp,
        waits_for_approval: bool,
        now: Timestamp,
        quiet_after: f64,
    ) -> TaskHealth {
        if waits_for_approval {
            return TaskHealth::Waiting;
        }
        let silent = now.duration_since(last_sign).as_secs_f64();
        if silent >= quiet_after {
            TaskHealth::Quiet {
                seconds: silent.trunc() as i64,
            }
        } else {
            TaskHealth::Working
        }
    }

    /// "3 min", "1 h 05 min", "40 s".
    pub fn span(seconds: i64) -> String {
        if seconds < 60 {
            return format!("{} s", seconds.max(0));
        }
        if seconds < 3600 {
            return format!("{} min", seconds / 60);
        }
        format!("{} h {:02} min", seconds / 3600, seconds % 3600 / 60)
    }
}
