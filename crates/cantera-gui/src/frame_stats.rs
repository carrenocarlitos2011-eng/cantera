//! Rolling mean of frame times, shown when `CANTERA_FPS` is set.

use std::collections::VecDeque;
use std::sync::mpsc::{self, SyncSender};

pub struct FrameStats {
    window: usize,
    samples: VecDeque<f32>,
    log: Option<SyncSender<f32>>,
}

impl FrameStats {
    pub fn new(window: usize) -> Self {
        Self {
            window: window.max(1),
            samples: VecDeque::with_capacity(window),
            log: None,
        }
    }

    pub fn with_logging(window: usize) -> Self {
        let mut stats = Self::new(window);
        let (log, samples) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            while let Ok(ms) = samples.recv() {
                eprintln!("frame {ms:.3} ms");
            }
        });
        stats.log = Some(log);
        stats
    }

    pub fn log_mean(&self, ms: f32) {
        if let Some(log) = &self.log {
            // Diagnostic output can block on disk or a slow reader.
            let _ = log.try_send(ms);
        }
    }

    pub fn push(&mut self, dt_secs: f32) {
        if self.samples.len() == self.window {
            self.samples.pop_front();
        }
        self.samples.push_back(dt_secs);
    }

    /// Mean frame time in milliseconds, `None` before the first sample.
    pub fn mean_ms(&self) -> Option<f32> {
        if self.samples.is_empty() {
            return None;
        }
        Some(self.samples.iter().sum::<f32>() / self.samples.len() as f32 * 1000.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Option<f32>, b: f32) -> bool {
        a.is_some_and(|a| (a - b).abs() < 1e-3)
    }

    #[test]
    fn empty_has_no_mean() {
        assert_eq!(FrameStats::new(3).mean_ms(), None);
    }

    #[test]
    fn mean_of_window() {
        let mut s = FrameStats::new(3);
        for dt in [0.010, 0.020, 0.030] {
            s.push(dt);
        }
        assert!(close(s.mean_ms(), 20.0));
    }

    #[test]
    fn old_samples_drop_out() {
        let mut s = FrameStats::new(2);
        for dt in [0.010, 0.020, 0.040] {
            s.push(dt);
        }
        assert!(close(s.mean_ms(), 30.0));
    }

    #[test]
    fn reporting_a_frame_does_not_wait_for_a_slow_writer() {
        let (log, samples) = mpsc::sync_channel(1);
        log.send(10.0).unwrap();
        let mut stats = FrameStats::new(1);
        stats.log = Some(log);
        let (done, completion) = mpsc::channel();
        let ui = std::thread::spawn(move || {
            stats.log_mean(11.0);
            done.send(()).unwrap();
        });
        completion
            .recv_timeout(std::time::Duration::from_secs(1))
            .unwrap();
        assert_eq!(samples.try_recv(), Ok(10.0));
        ui.join().unwrap();
    }
}
