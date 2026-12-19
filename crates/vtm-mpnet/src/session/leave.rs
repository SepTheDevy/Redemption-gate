//! The steps of a leave after the leave control (`session` §9.1, §9.5; `dplay profile` §8 point 1,
//! §2.1 point 3): DirectPlay's send queue is checked at once and then every 500 ms, payloads still waiting in it are
//! cancelled; once it is empty the side waits 1000 ms, then destroys its players and closes the session (the
//! deletions of §8 points 2 and 3 go out); 2.5 – 3 s after that last DirectPlay message the stream connections are
//! reset. The engine runs these steps over its updates in the background: the screen does not wait.

use vtm_dplay::engine::Endpoint;

use crate::dp::DpDriver;

/// The period of the send-queue check; the first check comes at the leave control.
pub const QUEUE_CHECK_MS: u64 = 500;

/// The wait after the send queue is found empty, before the players are destroyed.
/// O: the deletions crossed the wire 1.03 – 1.10 s after the leave control (goldens `mp/session` and `mp/forming`,
/// both runs each) and 1.00 s after the refusal of the rejected joiner (`mp/dupname`).
pub const LEAVE_WAIT_MS: u64 = 1_000;

/// The time from the session's close (its last DirectPlay message, the deletions) to the reset of the stream
/// connections. The spec
/// gives the range only; the engine takes its middle.
pub const RESET_AFTER_MS: u64 = 2_750;

/// Where a leave stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leave {
    /// The send queue is checked at `check`; waiting payloads are cancelled and checked again 500 ms later.
    Queue { check: u64 },
    /// The queue was found empty: the players are destroyed and the session closed at `at`.
    Wait { at: u64 },
    /// The session is closed (its deletions sent): the stream connections are reset at `at`.
    Linger { at: u64 },
    /// Nothing more to do; the session can be dropped.
    Done,
}

impl Leave {
    /// The leave control at `now`: the first queue check is due at once.
    pub fn start(now: u64) -> Leave {
        Leave::Queue { check: now }
    }

    /// A session that is already closed (no players of its own left to destroy: a join that failed or was given up):
    /// only the reset of its connections is still to come.
    pub fn closed(now: u64) -> Leave {
        Leave::Linger {
            at: now + RESET_AFTER_MS,
        }
    }

    /// The players are still in the session (the deletions have not gone out).
    pub fn before_close(&self) -> bool {
        matches!(self, Leave::Queue { .. } | Leave::Wait { .. })
    }

    /// Takes every step due at `now` (the driver is polled by the caller before). Returns true once the leave is done.
    pub fn step(&mut self, now: u64, ep: &mut Endpoint, driver: &mut dyn DpDriver) -> bool {
        loop {
            match *self {
                Leave::Queue { check } if now >= check => {
                    if ep.send_queue() == 0 {
                        *self = Leave::Wait {
                            at: check + LEAVE_WAIT_MS,
                        };
                    } else {
                        ep.cancel_send_queue();
                        *self = Leave::Queue {
                            check: check + QUEUE_CHECK_MS,
                        };
                    }
                }
                Leave::Wait { at } if now >= at => {
                    ep.close(now);
                    driver.poll(ep);
                    *self = Leave::closed(now);
                }
                Leave::Linger { at } if now >= at => {
                    driver.reset();
                    *self = Leave::Done;
                }
                Leave::Done => return true,
                _ => return false,
            }
        }
    }

    /// The program ends while the leave runs: the remaining steps at once (the deletions, if not yet sent, then the
    /// reset).
    pub fn finish(&mut self, now: u64, ep: &mut Endpoint, driver: &mut dyn DpDriver) {
        if self.before_close() {
            ep.cancel_send_queue();
            ep.close(now);
            driver.poll(ep);
        }
        if *self != Leave::Done {
            driver.reset();
        }
        *self = Leave::Done;
    }
}
