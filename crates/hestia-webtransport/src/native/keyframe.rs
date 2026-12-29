//! Bounded keyframe feedback for native WebTransport media receivers.

use std::future::pending;
use std::time::Duration;

use tokio::task::JoinSet;
use tokio::time::{Instant, sleep_until, timeout};
use web_transport::Session;

use super::KEYFRAME_REQUEST_INTERVAL;
use crate::media::VideoFrameAssembler;
use crate::request_keyframe;

const RETRY_INTERVAL: Duration = Duration::from_millis(500);
/// How long the rest of a picture may take once a later one has begun to
/// arrive. GameStream's receiver starts with the same time.
const REORDER_WINDOW: Duration = Duration::from_millis(6);

/// Schedule a request as soon as a receiver detects a recovery window, and
/// keep a single request in flight until a keyframe arrives or the route ends.
pub struct KeyframeRequests {
    earliest: Instant,
    due: Option<Instant>,
    in_flight: JoinSet<()>,
    /// Doubles each time a picture was only reordered, up to the retry interval.
    reorder_window: Duration,
    late: Option<u32>,
    /// The late picture a request took for lost.
    presumed_lost: Option<u32>,
}

impl KeyframeRequests {
    /// Claiming media has already asked the host for the first keyframe.
    pub fn after_attach() -> Self {
        Self::at_attach(Instant::now())
    }

    fn at_attach(now: Instant) -> Self {
        Self {
            earliest: now + KEYFRAME_REQUEST_INTERVAL,
            due: Some(now + RETRY_INTERVAL),
            in_flight: JoinSet::new(),
            reorder_window: REORDER_WINDOW,
            late: None,
            presumed_lost: None,
        }
    }

    /// Request a keyframe when the decoder or the assembler needs one, or when
    /// the next picture seems lost. That picture still plays if it arrives.
    pub fn follow(&mut self, assembler: &VideoFrameAssembler, decoder_needs_keyframe: bool) {
        self.follow_at(assembler, decoder_needs_keyframe, Instant::now());
    }

    fn follow_at(&mut self, assembler: &VideoFrameAssembler, decoder_needs_keyframe: bool, now: Instant) {
        if self.presumed_lost.is_some() && self.presumed_lost == assembler.last_reordered() {
            self.presumed_lost = None;
            self.reorder_window = (self.reorder_window * 2).min(RETRY_INTERVAL);
        }
        let needed = decoder_needs_keyframe || assembler.needs_keyframe();
        let late = assembler.late_picture();
        if needed || late.is_none() {
            self.set_needed_at(needed, now);
        } else if self.late.is_none() {
            self.due.get_or_insert((now + self.reorder_window).max(self.earliest));
        } else if self.late != late {
            // The previous late picture has arrived.
            self.due = Some((now + self.reorder_window).max(self.earliest));
        }
        self.late = late;
    }

    pub fn set_needed(&mut self, needed: bool) {
        self.set_needed_at(needed, Instant::now());
    }

    fn set_needed_at(&mut self, needed: bool, now: Instant) {
        if needed {
            self.due.get_or_insert(now.max(self.earliest));
        } else {
            self.due = None;
        }
    }

    fn requested_at(&mut self, now: Instant) {
        self.earliest = now + KEYFRAME_REQUEST_INTERVAL;
        self.due = Some(now + RETRY_INTERVAL);
        self.presumed_lost = self.late;
    }

    /// Reap the in-flight request or wait for and dispatch the next one.
    /// Returns true when a request starts. Media reception can keep running.
    pub async fn advance(&mut self, session: &Session) -> bool {
        if !self.in_flight.is_empty() {
            let _ = self.in_flight.join_next().await;
            return false;
        }
        let Some(due) = self.due else {
            return pending().await;
        };
        sleep_until(due).await;
        self.requested_at(Instant::now());
        let session = session.clone();
        self.in_flight.spawn(async move {
            let _ = timeout(RETRY_INTERVAL, request_keyframe(&session)).await;
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::frame_datagrams_with_repair;

    #[test]
    fn the_first_keyframe_cancels_the_attach_retry() {
        let attach = Instant::now();
        let mut requests = KeyframeRequests::at_attach(attach);
        requests.set_needed_at(true, attach + Duration::from_millis(5));
        assert_eq!(requests.due, Some(attach + RETRY_INTERVAL));
        requests.set_needed_at(false, attach + Duration::from_millis(20));
        assert_eq!(requests.due, None);

        let gap = attach + Duration::from_millis(550);
        requests.set_needed_at(true, gap);
        assert_eq!(requests.due, Some(gap));
    }

    #[test]
    fn a_new_gap_obeys_the_host_interval_and_does_not_delay_a_pending_retry() {
        let attach = Instant::now();
        let mut requests = KeyframeRequests::at_attach(attach);
        requests.set_needed_at(false, attach);
        requests.set_needed_at(true, attach + Duration::from_millis(100));
        let first = attach + KEYFRAME_REQUEST_INTERVAL;
        assert_eq!(requests.due, Some(first));

        requests.requested_at(first);
        requests.set_needed_at(true, first + Duration::from_millis(140));
        assert_eq!(requests.due, Some(first + RETRY_INTERVAL));

        requests.set_needed_at(false, first + Duration::from_millis(150));
        requests.set_needed_at(true, first + Duration::from_millis(160));
        assert_eq!(requests.due, Some(first + KEYFRAME_REQUEST_INTERVAL));
    }

    /// Plays 600 pictures sent every `period` microseconds, whose packets are
    /// each delayed by up to `jitter` microseconds. Returns when keyframes were
    /// requested, in milliseconds, and how many pictures played before a gap.
    fn replay(period: u64, bytes: usize, jitter: u64, lost: Option<u32>) -> (Vec<u64>, u32) {
        let mut random = 0x2545_f491_u32;
        let mut arrivals = Vec::new();
        for number in (0..600).filter(|&number| lost != Some(number)) {
            let picture = vec![1; bytes];
            let packets = frame_datagrams_with_repair(number, 0, &picture).unwrap();
            for (index, packet) in packets.enumerate() {
                random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let delay = 50 * index as u64 + u64::from(random >> 8) % (jitter + 1);
                arrivals.push((u64::from(number) * period + delay, packet));
            }
        }
        arrivals.sort_by_key(|arrival| arrival.0);

        let start = Instant::now();
        let mut assembler = VideoFrameAssembler::default();
        let mut keyframes = KeyframeRequests::at_attach(start);
        keyframes.set_needed_at(false, start);
        let (mut requests, mut played) = (Vec::new(), 0);
        for (at, packet) in arrivals {
            let now = start + Duration::from_micros(at);
            if let Some(due) = keyframes.due.filter(|&due| due <= now) {
                requests.push((due - start).as_millis() as u64);
                keyframes.requested_at(due);
            }
            assembler.insert_recovering(&packet).unwrap();
            while assembler.take_next_recovering(|_| false).is_some() {
                played += 1;
            }
            keyframes.follow_at(&assembler, false, now);
        }
        (requests, played)
    }

    #[test]
    fn the_wait_for_a_reordered_picture_stops_growing() {
        let mut assembler = VideoFrameAssembler::default();
        let mut now = Instant::now();
        let mut keyframes = KeyframeRequests::at_attach(now);
        for number in (0..200).step_by(2) {
            for late in [number + 1, number] {
                let packet = frame_datagrams_with_repair(late, 0, &[1]).unwrap().next().unwrap();
                assembler.insert_recovering(&packet).unwrap();
                while assembler.take_next_recovering(|_| false).is_some() {}
                keyframes.follow_at(&assembler, false, now);
                // The request goes out while the first picture is late.
                keyframes.requested_at(now);
                now += RETRY_INTERVAL;
            }
        }
        assert_eq!(keyframes.reorder_window, RETRY_INTERVAL);
    }

    #[test]
    fn a_lost_picture_is_noticed_soon_after_the_next_one_begins() {
        // 60 fps, and the 12 fps of a still screen.
        for period in [16_667, 83_333] {
            for bytes in [500, 20_000] {
                let (requests, played) = replay(period, bytes, 0, Some(100));
                let next = 101 * period / 1000;
                assert!((next..=next + 7).contains(&requests[0]), "{} after {next}", requests[0]);
                assert_eq!(played, 100);
            }
        }
    }

    #[test]
    fn reordered_pictures_all_play_and_soon_stop_causing_requests() {
        for (period, jitter, most) in [(16_667, 20_000, 0), (16_667, 40_000, 4), (8_333, 20_000, 4)] {
            for bytes in [500, 20_000] {
                let (requests, played) = replay(period, bytes, jitter, None);
                assert!(requests.len() <= most, "{jitter} us: {requests:?}");
                assert_eq!(played, 600);
            }
        }
    }
}
