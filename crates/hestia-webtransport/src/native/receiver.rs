//! Detection of a media receiver that disappeared without closing its session.

use std::time::Duration;

use quinn::Connection;

const CHECK_INTERVAL: Duration = Duration::from_millis(250);
const SILENT_CHECKS: u32 = 8;

/// A receiver acknowledges media as it arrives. Without media to acknowledge,
/// its silence says nothing, so a paused source doesn't count against it.
#[derive(Default)]
struct Silence {
    received: u64,
    sent: u64,
    checks: u32,
}

impl Silence {
    /// Compare the packets received with the media datagrams sent so far.
    fn check(&mut self, received: u64, sent: u64) -> bool {
        if received != self.received {
            *self = Self {
                received,
                sent,
                checks: 0,
            };
        } else if sent != self.sent {
            self.checks += 1;
        }
        self.checks >= SILENT_CHECKS
    }
}

/// Wait until the receiver has left about two seconds of media unanswered.
pub(super) async fn silent(connection: &Connection) {
    let mut silence = Silence::default();
    loop {
        tokio::time::sleep(CHECK_INTERVAL).await;
        let stats = connection.stats();
        if silence.check(stats.udp_rx.datagrams, stats.frame_tx.datagram) {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_unanswered_media_counts_as_silence() {
        let mut silence = Silence::default();
        assert!(!silence.check(5, 10));
        // The source is paused and everything sent was answered.
        assert!((0..100).all(|_| !silence.check(5, 10)));

        // An outage shorter than the limit starts over at the next answer.
        assert!((1..SILENT_CHECKS as u64).all(|sent| !silence.check(5, 10 + sent)));
        assert!(!silence.check(6, 20));
        assert!((1..SILENT_CHECKS as u64).all(|sent| !silence.check(6, 20 + sent)));
        // A full send window stops new media. The media before it still counts.
        assert!(silence.check(6, 27));
    }
}
