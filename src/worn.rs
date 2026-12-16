//! Worn / on-head detection with asymmetric hysteresis.
//!
//! Uses a 1-second sliding window of 50ms buckets over bias-corrected gyroscope and
//! accelerometer streams to distinguish micro-movements on a human head from sitting
//! dead still on a desk (while rejecting transient desk vibration such as typing).
//! Also accepts direct hardware proximity updates if a sensor signal is available.

use crate::config::WornConfig;
use serde::Serialize;
use std::collections::VecDeque;

const BUCKET_DURATION_SECS: f64 = 0.05; // 50ms buckets -> 20 buckets = 1.0s sliding window
const MAX_BUCKETS: usize = 20;
/// Brief settling cooldown (ms) after a `TakenOff` transition so table bumps or
/// releasing the temples cannot immediately bounce `taken_off -> put_on`.
const POST_TAKE_OFF_COOLDOWN_MS: u64 = 2_500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WornState {
    Unknown,
    Worn,
    NotWorn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WornSource {
    None,
    Motion,
    Proximity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WornTransition {
    /// Glasses settled as worn immediately after plug-in.
    InitialWorn,
    /// Glasses settled as resting on desk immediately after plug-in (must NOT lock screen).
    InitialNotWorn,
    /// Active transition `worn -> not_worn` (triggers take-off actions).
    TakenOff,
    /// Active transition `not_worn -> worn` (triggers put-on actions).
    PutOn,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct MotionMetrics {
    /// 50ms bucket-averaged 3D gyro RMS (rad/s, suppresses 1kHz MEMS white noise ~7x).
    pub gyro_rms: f64,
    /// Unfiltered 1kHz 3D gyro RMS (rad/s) for diagnostics.
    pub raw_gyro_rms: f64,
    pub accel_std: f64,
    pub angle_excursion_deg: f64,
    pub still_secs: f64,
    pub move_secs: f64,
    pub upside_down: bool,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct WornSnapshot {
    pub state: WornState,
    pub worn: bool,
    pub confidence: f64,
    pub source: WornSource,
    pub since_ms: u64,
    pub motion: Option<MotionMetrics>,
}

#[derive(Debug, Clone, Copy, Default)]
struct MotionBucket {
    dt_sum: f64,
    count: u32,
    gyro_sq_sum: f64,
    /// Integrated angular displacement vector `sum(g * dt)` in radians.
    angle_vec: [f64; 3],
    accel_sum: [f64; 3],
    accel_sq_sum: f64,
}

pub struct WornDetector {
    cfg: WornConfig,
    state: WornState,
    source: WornSource,
    since_ms: u64,
    confidence: f64,

    current: MotionBucket,
    buckets: VecDeque<MotionBucket>,
    still_secs: f64,
    move_secs: f64,
    last_metrics: Option<MotionMetrics>,
    last_time_ns: Option<u64>,
    last_taken_off_ms: Option<u64>,
}

impl WornDetector {
    pub fn new(cfg: WornConfig, now_ms: u64) -> Self {
        Self {
            cfg,
            state: WornState::Unknown,
            source: WornSource::None,
            since_ms: now_ms,
            confidence: 0.0,
            current: MotionBucket::default(),
            buckets: VecDeque::with_capacity(MAX_BUCKETS + 1),
            still_secs: 0.0,
            move_secs: 0.0,
            last_metrics: None,
            last_time_ns: None,
            last_taken_off_ms: None,
        }
    }

    pub fn reset(&mut self, now_ms: u64) {
        self.state = WornState::Unknown;
        self.source = WornSource::None;
        self.since_ms = now_ms;
        self.confidence = 0.0;
        self.current = MotionBucket::default();
        self.buckets.clear();
        self.still_secs = 0.0;
        self.move_secs = 0.0;
        self.last_metrics = None;
        self.last_time_ns = None;
        self.last_taken_off_ms = None;
    }

    pub fn update_config(&mut self, cfg: WornConfig) {
        self.cfg = cfg;
        if !self.cfg.enabled {
            self.still_secs = 0.0;
            self.move_secs = 0.0;
        }
    }

    pub fn snapshot(&self) -> WornSnapshot {
        WornSnapshot {
            state: self.state,
            worn: self.state == WornState::Worn,
            confidence: self.confidence,
            source: self.source,
            since_ms: self.since_ms,
            motion: self.last_metrics,
        }
    }

    /// Direct hardware proximity sensor hook (for future or model-specific proximity feeds).
    pub fn update_proximity(&mut self, is_worn: bool, now_ms: u64) -> Option<WornTransition> {
        if !self.cfg.enabled {
            return None;
        }
        self.source = WornSource::Proximity;
        self.confidence = 1.0;
        let target = if is_worn {
            WornState::Worn
        } else {
            WornState::NotWorn
        };
        self.transition_to(target, now_ms)
    }

    /// Ingest one bias-corrected gyro (`rad/s`) and raw accel (`m/s^2`) IMU sample.
    pub fn update_imu(
        &mut self,
        device_time_ns: u64,
        gyro_rad_s: [f64; 3],
        accel_m_s2: [f64; 3],
        now_ms: u64,
    ) -> Option<WornTransition> {
        if !self.cfg.enabled || self.source == WornSource::Proximity {
            return None;
        }

        let dt = match self.last_time_ns {
            Some(prev) if device_time_ns > prev => {
                let d = (device_time_ns - prev) as f64 * 1e-9;
                if d <= 0.05 { d } else { 0.001 }
            }
            _ => 0.001,
        };
        self.last_time_ns = Some(device_time_ns);

        self.current.dt_sum += dt;
        self.current.count += 1;
        self.current.gyro_sq_sum += gyro_rad_s[0] * gyro_rad_s[0]
            + gyro_rad_s[1] * gyro_rad_s[1]
            + gyro_rad_s[2] * gyro_rad_s[2];
        for i in 0..3 {
            self.current.angle_vec[i] += gyro_rad_s[i] * dt;
            self.current.accel_sum[i] += accel_m_s2[i];
        }
        self.current.accel_sq_sum += accel_m_s2[0] * accel_m_s2[0]
            + accel_m_s2[1] * accel_m_s2[1]
            + accel_m_s2[2] * accel_m_s2[2];

        if self.current.dt_sum < BUCKET_DURATION_SECS {
            return None;
        }

        let completed = std::mem::take(&mut self.current);
        let step_dt = completed.dt_sum;
        if self.buckets.len() >= MAX_BUCKETS {
            self.buckets.pop_front();
        }
        self.buckets.push_back(completed);

        // Need at least 200ms (4 buckets) before evaluating metrics.
        if self.buckets.len() < 4 {
            return None;
        }

        self.evaluate_window(step_dt, now_ms)
    }

    fn evaluate_window(&mut self, step_dt: f64, now_ms: u64) -> Option<WornTransition> {
        let mut total_count = 0u64;
        let mut gyro_sq_sum = 0.0;
        let mut net_angle = [0.0; 3];
        let mut accel_sum = [0.0; 3];
        let mut accel_sq_sum = 0.0;
        let mut window_dt = 0.0;

        for b in &self.buckets {
            total_count += b.count as u64;
            window_dt += b.dt_sum;
            gyro_sq_sum += b.gyro_sq_sum;
            accel_sq_sum += b.accel_sq_sum;
            for i in 0..3 {
                net_angle[i] += b.angle_vec[i];
                accel_sum[i] += b.accel_sum[i];
            }
        }

        if total_count == 0 || window_dt <= 0.0 {
            return None;
        }

        let n = total_count as f64;
        // Unfiltered 1kHz 3D angular speed RMS (rad/s)
        let raw_gyro_rms = (gyro_sq_sum / n).sqrt();

        // 50ms bucket-averaged 3D gyro RMS (mean-removed across window to ignore residual bias).
        // Cuts uncorrelated 1kHz MEMS white noise ~7x (from ~0.0023 to ~0.0005 rad/s on a desk)
        // while keeping 0.1–10 Hz human head micro-motion intact.
        let mean_rate = [
            net_angle[0] / window_dt,
            net_angle[1] / window_dt,
            net_angle[2] / window_dt,
        ];
        let mut lp_sq_sum = 0.0;
        let mut valid_buckets = 0u32;
        for b in &self.buckets {
            if b.dt_sum > 1e-6 {
                let rx = b.angle_vec[0] / b.dt_sum - mean_rate[0];
                let ry = b.angle_vec[1] / b.dt_sum - mean_rate[1];
                let rz = b.angle_vec[2] / b.dt_sum - mean_rate[2];
                lp_sq_sum += rx * rx + ry * ry + rz * rz;
                valid_buckets += 1;
            }
        }
        let lp_fluct_rms = if valid_buckets > 0 {
            (lp_sq_sum / valid_buckets as f64).sqrt()
        } else {
            raw_gyro_rms
        };
        // Include steady angular velocity magnitude (mean_rate) when it exceeds small bias jitter
        // so smooth constant-speed turns still register strongly in `gyro_rms`.
        let mean_rate_mag = (mean_rate[0] * mean_rate[0]
            + mean_rate[1] * mean_rate[1]
            + mean_rate[2] * mean_rate[2])
            .sqrt();
        let gyro_rms = lp_fluct_rms.max(mean_rate_mag);

        // Net integrated rotation angle normalized to a 1-second equivalent rate (deg/s)
        let angle_rad = (net_angle[0] * net_angle[0]
            + net_angle[1] * net_angle[1]
            + net_angle[2] * net_angle[2])
            .sqrt();
        let angle_excursion_deg = angle_rad.to_degrees() / window_dt;

        // 3D accelerometer vector std-dev around window mean (m/s^2)
        let mean_a = [accel_sum[0] / n, accel_sum[1] / n, accel_sum[2] / n];
        let mean_a_sq = mean_a[0] * mean_a[0] + mean_a[1] * mean_a[1] + mean_a[2] * mean_a[2];
        let accel_var = (accel_sq_sum / n - mean_a_sq).max(0.0);
        let accel_std = accel_var.sqrt();

        // In head frame (+Y = Up), upright has mean_a[1] ≈ +9.8; clearly upside down has mean_a[1] < -0.5g.
        let accel_mag = mean_a_sq.sqrt();
        let upside_down = accel_mag > 5.0 && mean_a[1] < -0.5 * accel_mag;

        let is_dead_still = gyro_rms <= self.cfg.still_gyro_rms
            && accel_std <= self.cfg.still_accel_std
            && angle_excursion_deg <= self.cfg.still_angle_excursion_deg;

        // Put-on requires real angular displacement (filters out desk typing / table bumps)
        let is_pickup_moving = (gyro_rms >= self.cfg.move_gyro_rms
            && angle_excursion_deg >= self.cfg.move_angle_excursion_deg)
            || (gyro_rms >= self.cfg.still_gyro_rms * 3.0
                && angle_excursion_deg >= 0.45);

        if is_dead_still {
            self.still_secs += step_dt;
            self.move_secs = (self.move_secs - step_dt * 2.0).max(0.0);
        } else if is_pickup_moving {
            self.move_secs += step_dt;
            self.still_secs = 0.0;
        } else {
            // Hysteresis deadband: gentle head sway resets stillness when worn,
            // but does not trigger put-on when sitting on a desk.
            if self.state == WornState::Worn {
                self.still_secs = 0.0;
            }
            self.move_secs = (self.move_secs - step_dt * 0.5).max(0.0);
        }

        self.source = WornSource::Motion;
        self.last_metrics = Some(MotionMetrics {
            gyro_rms,
            raw_gyro_rms,
            accel_std,
            angle_excursion_deg,
            still_secs: self.still_secs,
            move_secs: self.move_secs,
            upside_down,
        });

        let effective_off_delay = if upside_down {
            self.cfg
                .upside_down_off_delay_secs
                .min(self.cfg.off_delay_secs)
        } else {
            self.cfg.off_delay_secs
        };

        let transition = match self.state {
            WornState::Unknown => {
                if self.move_secs >= self.cfg.on_delay_secs {
                    self.confidence = 0.9;
                    self.transition_to(WornState::Worn, now_ms)
                } else if self.still_secs >= self.cfg.initial_decide_secs {
                    self.confidence = 0.9;
                    self.transition_to(WornState::NotWorn, now_ms)
                } else {
                    self.confidence = 0.2;
                    None
                }
            }
            WornState::Worn => {
                if self.still_secs >= effective_off_delay {
                    self.confidence = 0.95;
                    self.transition_to(WornState::NotWorn, now_ms)
                } else {
                    let frac = (self.still_secs / effective_off_delay.max(0.1)).clamp(0.0, 1.0);
                    self.confidence = 0.95 - 0.35 * frac;
                    None
                }
            }
            WornState::NotWorn => {
                let in_cooldown = self
                    .last_taken_off_ms
                    .is_some_and(|t| now_ms.saturating_sub(t) < POST_TAKE_OFF_COOLDOWN_MS);
                if in_cooldown {
                    self.move_secs = 0.0;
                    self.confidence = 0.95;
                    None
                } else if self.move_secs >= self.cfg.on_delay_secs {
                    self.confidence = 0.95;
                    self.transition_to(WornState::Worn, now_ms)
                } else {
                    let frac = (self.move_secs / self.cfg.on_delay_secs.max(0.1)).clamp(0.0, 1.0);
                    self.confidence = 0.95 - 0.35 * frac;
                    None
                }
            }
        };

        transition
    }

    fn transition_to(&mut self, target: WornState, now_ms: u64) -> Option<WornTransition> {
        let prev = self.state;
        if prev == target {
            return None;
        }
        self.state = target;
        self.since_ms = now_ms;
        self.still_secs = 0.0;
        self.move_secs = 0.0;
        match (prev, target) {
            (WornState::Unknown, WornState::Worn) => Some(WornTransition::InitialWorn),
            (WornState::Unknown, WornState::NotWorn) => Some(WornTransition::InitialNotWorn),
            (WornState::Worn, WornState::NotWorn) => {
                self.last_taken_off_ms = Some(now_ms);
                Some(WornTransition::TakenOff)
            }
            (WornState::NotWorn, WornState::Worn) => {
                self.last_taken_off_ms = None;
                Some(WornTransition::PutOn)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed_samples(
        det: &mut WornDetector,
        start_ms: &mut u64,
        seconds: f64,
        mut sample_fn: impl FnMut(usize) -> ([f64; 3], [f64; 3]),
    ) -> Vec<WornTransition> {
        let mut transitions = Vec::new();
        let steps = (seconds * 1000.0) as usize;
        for i in 0..steps {
            *start_ms += 1;
            let ts_ns = *start_ms * 1_000_000;
            let (g, a) = sample_fn(i);
            if let Some(t) = det.update_imu(ts_ns, g, a, *start_ms) {
                transitions.push(t);
            }
        }
        transitions
    }

    #[test]
    fn desk_connect_settles_not_worn_without_taken_off_action() {
        let mut det = WornDetector::new(WornConfig::default(), 0);
        let mut t = 0u64;
        // Tiny MEMS noise on desk (~0.002 rad/s, alternating sign -> ~0 net angle)
        let tr = feed_samples(&mut det, &mut t, 3.0, |i| {
            let s = if i % 2 == 0 { 0.002 } else { -0.002 };
            ([s, -s, s * 0.5], [0.0, 9.81, 0.0])
        });
        assert_eq!(tr, vec![WornTransition::InitialNotWorn]);
        assert_eq!(det.snapshot().state, WornState::NotWorn);
    }

    #[test]
    fn pickup_triggers_put_on_and_still_desk_triggers_taken_off() {
        let mut det = WornDetector::new(WornConfig::default(), 0);
        let mut t = 0u64;

        // Start on desk -> InitialNotWorn
        let tr0 = feed_samples(&mut det, &mut t, 2.5, |_| ([0.001, 0.0, 0.0], [0.0, 9.81, 0.0]));
        assert_eq!(tr0, vec![WornTransition::InitialNotWorn]);

        // Pick up and put on head (sustained rotation ~0.2 rad/s ≈ 11 deg/s for 1s)
        let tr1 = feed_samples(&mut det, &mut t, 1.2, |_| ([0.05, 0.20, 0.02], [0.1, 9.81, 0.2]));
        assert_eq!(tr1, vec![WornTransition::PutOn]);
        assert!(det.snapshot().worn);

        // Calm reading on head: subtle 0.25 Hz head sway (~0.02 rad/s ≈ 1.1 deg/s) for 8 seconds
        // Must NOT trigger TakenOff!
        let tr2 = feed_samples(&mut det, &mut t, 8.0, |i| {
            let phase = (i as f64) * 0.001 * 2.0 * std::f64::consts::PI * 0.25;
            ([0.015 * phase.sin(), 0.02 * phase.cos(), 0.005], [0.0, 9.81, 0.0])
        });
        assert!(tr2.is_empty(), "calm reading should not trigger take-off: {tr2:?}");
        assert!(det.snapshot().worn);

        // Set down on desk: dead still for 6 seconds -> TakenOff!
        let tr3 = feed_samples(&mut det, &mut t, 6.0, |i| {
            let n = if i % 2 == 0 { 0.0015 } else { -0.0015 };
            ([n, -n, n], [0.0, 9.81, 0.0])
        });
        assert_eq!(tr3, vec![WornTransition::TakenOff]);
        assert!(!det.snapshot().worn);
    }

    #[test]
    fn desk_typing_vibration_does_not_trigger_false_put_on() {
        let mut det = WornDetector::new(WornConfig::default(), 0);
        let mut t = 0u64;

        // Settle on desk
        feed_samples(&mut det, &mut t, 2.5, |_| ([0.0; 3], [0.0, 9.81, 0.0]));
        assert_eq!(det.snapshot().state, WornState::NotWorn);

        // High-frequency typing vibration: high alternating gyro spikes with ZERO net rotation
        let tr = feed_samples(&mut det, &mut t, 3.0, |i| {
            let s = if i % 2 == 0 { 0.06 } else { -0.06 };
            ([s, -s, s], [0.0, 9.81 + s * 2.0, 0.0])
        });
        assert!(tr.is_empty(), "typing vibration should not trigger put-on: {tr:?}");
        assert_eq!(det.snapshot().state, WornState::NotWorn);
    }

    #[test]
    fn brief_bump_immediately_after_take_off_does_not_bounce_to_put_on() {
        let mut det = WornDetector::new(WornConfig::default(), 0);
        let mut t = 0u64;

        // Start worn
        feed_samples(&mut det, &mut t, 1.2, |_| ([0.05, 0.25, 0.0], [0.0, 9.81, 0.0]));
        assert_eq!(det.snapshot().state, WornState::Worn);

        // Set down for 6s -> TakenOff
        let tr_off = feed_samples(&mut det, &mut t, 6.0, |_| ([0.0, 0.0, 0.0], [0.0, 9.81, 0.0]));
        assert_eq!(tr_off, vec![WornTransition::TakenOff]);

        // Brief temple/desk bump 1s after take-off must be ignored during cooldown
        let tr_bump = feed_samples(&mut det, &mut t, 1.0, |_| ([0.05, 0.20, 0.0], [0.0, 9.81, 0.0]));
        assert!(tr_bump.is_empty(), "post-take-off bump should be ignored: {tr_bump:?}");
        assert_eq!(det.snapshot().state, WornState::NotWorn);

        // Wait past cooldown, then genuinely pick up -> PutOn fires cleanly
        feed_samples(&mut det, &mut t, 2.0, |_| ([0.0, 0.0, 0.0], [0.0, 9.81, 0.0]));
        let tr_on = feed_samples(&mut det, &mut t, 1.0, |_| ([0.05, 0.25, 0.0], [0.0, 9.81, 0.0]));
        assert_eq!(tr_on, vec![WornTransition::PutOn]);
    }
}
