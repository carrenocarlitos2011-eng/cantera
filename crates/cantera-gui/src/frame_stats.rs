//! Rolling mean of frame times, shown when `CANTERA_FPS` is set.

use std::collections::VecDeque;

pub struct FrameStats {
    window: usize,
    samples: VecDeque<f32>,
}

impl FrameStats {
    pub fn new(window: usize) -> Self {
        Self {
            window: window.max(1),
            samples: VecDeque::with_capacity(window),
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
}
