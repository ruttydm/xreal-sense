//! 6-DOF Madgwick AHRS sensor fusion, online stationary gyro-bias estimation (ZUPT),
//! quaternion math, and Euler angle conversion for XREAL 1S / One series IMUs.
//!
//! Hardware coordinate convention (empirically verified on XREAL 1S `3318:043e`):
//! - Raw sensor frame is right-handed RDF: `+X` = Right, `+Y` = Down, `+Z` = Forward
//!   (upright accelerometer reads `ay ≈ -9.8 m/s^2`, reclined back reads `az > 0`,
//!   pitch-up = `+gx`, yaw-right = `+gy`, roll-right = `+gz`).
//! - We apply a proper SO(3) 180° rotation around `+X` (`[x, -y, -z]`) into head frame:
//!   `+X` = Right, `+Y` = Up, `+Z` = Back (right-handed).
//! - World frame: `+Y` = Up (aligned with gravity reaction vector at rest).
//! - Intrinsic YXZ Euler angles:
//!   - `yaw`   (around `+Y`): positive = turn head left
//!   - `pitch` (around `+X`): positive = look up
//!   - `roll`  (around `+Z`): negative = tilt right ear down, positive = tilt left ear down

use serde::Serialize;
use std::collections::VecDeque;

/// Unit quaternion in `[w, x, y, z]` order.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Quat {
    pub w: f64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Quat {
    pub const IDENTITY: Self = Self {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    pub fn from_wxyz(w: f64, x: f64, y: f64, z: f64) -> Self {
        Self { w, x, y, z }.normalized()
    }

    pub fn to_array(self) -> [f64; 4] {
        [self.w, self.x, self.y, self.z]
    }

    pub fn normalized(self) -> Self {
        let n = (self.w * self.w + self.x * self.x + self.y * self.y + self.z * self.z).sqrt();
        if n > 1e-12 && n.is_finite() {
            Self {
                w: self.w / n,
                x: self.x / n,
                y: self.y / n,
                z: self.z / n,
            }
        } else {
            Self::IDENTITY
        }
    }

    pub fn conjugate(self) -> Self {
        Self {
            w: self.w,
            x: -self.x,
            y: -self.y,
            z: -self.z,
        }
    }

    pub fn mul(self, rhs: Self) -> Self {
        Self {
            w: self.w * rhs.w - self.x * rhs.x - self.y * rhs.y - self.z * rhs.z,
            x: self.w * rhs.x + self.x * rhs.w + self.y * rhs.z - self.z * rhs.y,
            y: self.w * rhs.y - self.x * rhs.z + self.y * rhs.w + self.z * rhs.x,
            z: self.w * rhs.z + self.x * rhs.y - self.y * rhs.x + self.z * rhs.w,
        }
    }

    pub fn from_axis_angle(axis: [f64; 3], angle_rad: f64) -> Self {
        let half = 0.5 * angle_rad;
        let (s, c) = half.sin_cos();
        let norm = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
        if norm < 1e-12 {
            return Self::IDENTITY;
        }
        Self {
            w: c,
            x: axis[0] / norm * s,
            y: axis[1] / norm * s,
            z: axis[2] / norm * s,
        }
        .normalized()
    }

    /// Construct a gravity-aligned initial quaternion (zero yaw) from a measured gravity reaction
    /// vector `accel` in the sensor frame, assuming world `+Y = (0, 1, 0)` is up.
    pub fn from_gravity_y_up(accel: [f64; 3]) -> Self {
        let norm = (accel[0] * accel[0] + accel[1] * accel[1] + accel[2] * accel[2]).sqrt();
        if norm < 1e-6 || !norm.is_finite() {
            return Self::IDENTITY;
        }
        // Unit gravity vector in sensor frame: g_s = R^T * (0, 1, 0)
        // We want the shortest rotation q such that q * g_s * q* = (0, 1, 0).
        let gx = accel[0] / norm;
        let gy = accel[1] / norm;
        let gz = accel[2] / norm;

        let dot = gy; // dot(g_s, (0, 1, 0))
        if dot > 0.999_999 {
            return Self::IDENTITY;
        }
        if dot < -0.999_999 {
            // Upside down: 180° around X
            return Self {
                w: 0.0,
                x: 1.0,
                y: 0.0,
                z: 0.0,
            };
        }
        // cross(g_s, (0, 1, 0)) = (-gz, 0, gx)
        Self {
            w: 1.0 + dot,
            x: -gz,
            y: 0.0,
            z: gx,
        }
        .normalized()
    }

    /// Convert to intrinsic YXZ Euler angles in degrees: `(yaw, pitch, roll)`.
    pub fn to_euler_deg(self) -> EulerDeg {
        let q = self.normalized();
        let (w, x, y, z) = (q.w, q.x, q.y, q.z);

        let r02 = 2.0 * (x * z + w * y);
        let r22 = 1.0 - 2.0 * (x * x + y * y);
        let r12 = 2.0 * (y * z - w * x);
        let r10 = 2.0 * (x * y + w * z);
        let r11 = 1.0 - 2.0 * (x * x + z * z);

        let sin_pitch = (-r12).clamp(-1.0, 1.0);
        let pitch = sin_pitch.asin();
        let yaw = r02.atan2(r22);
        let roll = r10.atan2(r11);

        EulerDeg {
            yaw: yaw.to_degrees(),
            pitch: pitch.to_degrees(),
            roll: roll.to_degrees(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct EulerDeg {
    pub yaw: f64,
    pub pitch: f64,
    pub roll: f64,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct FusedPose {
    pub device_time_ns: u64,
    pub quat: [f64; 4],
    pub euler_deg: EulerDeg,
    pub relative_deg: EulerDeg,
    pub gyro_rad_s: [f64; 3],
    pub accel_m_s2: [f64; 3],
    pub gyro_bias_rad_s: [f64; 3],
    pub temperature_c: f32,
    pub calibrated: bool,
}

/// Configuration for sensor fusion and optional physical mounting alignment.
#[derive(Debug, Clone, Copy)]
pub struct FusionConfig {
    /// Madgwick filter gain (beta). Lower = smoother / less accel noise, higher = faster gravity lock.
    pub beta: f64,
    /// Optional mounting pitch offset in degrees (applied around +X to align IMU die to display frame).
    pub mount_pitch_deg: f64,
    /// Initial stationary samples required to mark initial gyro bias calibration complete.
    pub initial_cal_samples: usize,
    /// Gyro std-dev threshold (rad/s) below which a window counts as stationary for ZUPT bias tracking.
    pub zupt_std_threshold: f64,
}

impl Default for FusionConfig {
    fn default() -> Self {
        Self {
            beta: 0.04,
            mount_pitch_deg: 0.0,
            initial_cal_samples: 250,
            zupt_std_threshold: 0.012,
        }
    }
}

pub struct SensorFusion {
    cfg: FusionConfig,
    q: Quat,
    initialized: bool,
    zero_ref: Quat,
    mount_rot: Quat,
    last_time_ns: Option<u64>,

    // Online stationary gyro bias tracker (ZUPT) with O(1) rolling sums
    gyro_bias: [f64; 3],
    cal_samples_collected: usize,
    calibrated: bool,
    zupt_window: VecDeque<[f64; 3]>,
    zupt_sum: [f64; 3],
    zupt_sq_sum: f64,
}

impl SensorFusion {
    pub fn new(cfg: FusionConfig) -> Self {
        let mount_rot = if cfg.mount_pitch_deg.abs() > 1e-6 {
            Quat::from_axis_angle([1.0, 0.0, 0.0], cfg.mount_pitch_deg.to_radians())
        } else {
            Quat::IDENTITY
        };
        Self {
            cfg,
            q: Quat::IDENTITY,
            initialized: false,
            zero_ref: Quat::IDENTITY,
            mount_rot,
            last_time_ns: None,
            gyro_bias: [0.0; 3],
            cal_samples_collected: 0,
            calibrated: false,
            zupt_window: VecDeque::with_capacity(128),
            zupt_sum: [0.0; 3],
            zupt_sq_sum: 0.0,
        }
    }

    /// Set the current orientation as the zero reference for `relative_deg`.
    pub fn recenter(&mut self) {
        self.zero_ref = self.current_mounted_quat();
    }

    /// Clear learned gyro bias and restart stationary calibration.
    pub fn recalibrate(&mut self) {
        self.gyro_bias = [0.0; 3];
        self.cal_samples_collected = 0;
        self.calibrated = false;
        self.zupt_window.clear();
        self.zupt_sum = [0.0; 3];
        self.zupt_sq_sum = 0.0;
    }

    pub fn is_calibrated(&self) -> bool {
        self.calibrated
    }

    pub fn gyro_bias(&self) -> [f64; 3] {
        self.gyro_bias
    }

    fn current_mounted_quat(&self) -> Quat {
        self.q.mul(self.mount_rot).normalized()
    }

    /// Ingest one raw IMU sample (in XREAL 1S RDF sensor frame) and return the updated orientation pose.
    pub fn update(
        &mut self,
        device_time_ns: u64,
        raw_gyro: [f32; 3],
        raw_accel: [f32; 3],
        temperature_c: f32,
    ) -> FusedPose {
        // Proper SO(3) 180° rotation around +X: RDF (Right, Down, Forward) -> Head (Right, Up, Back)
        let g = [
            raw_gyro[0] as f64,
            -(raw_gyro[1] as f64),
            -(raw_gyro[2] as f64),
        ];
        let a = [
            raw_accel[0] as f64,
            -(raw_accel[1] as f64),
            -(raw_accel[2] as f64),
        ];

        // Compute dt from hardware nanosecond timestamp (clamped to handle startup/glitches).
        let dt = match self.last_time_ns {
            Some(prev) if device_time_ns > prev => {
                let d = (device_time_ns - prev) as f64 * 1e-9;
                if d <= 0.05 { d } else { 0.001 }
            }
            _ => 0.001,
        };
        self.last_time_ns = Some(device_time_ns);

        // Snap to gravity on the very first valid accel sample.
        if !self.initialized {
            let a_norm = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
            if a_norm > 1.0 && a_norm < 30.0 {
                self.q = Quat::from_gravity_y_up(a);
                self.zero_ref = self.current_mounted_quat();
                self.initialized = true;
            }
        }

        // Update online ZUPT gyro bias estimator when stationary.
        self.update_zupt_bias(g);

        let gx = g[0] - self.gyro_bias[0];
        let gy = g[1] - self.gyro_bias[1];
        let gz = g[2] - self.gyro_bias[2];

        self.madgwick_step_y_up(gx, gy, gz, a[0], a[1], a[2], dt);

        let abs_q = self.current_mounted_quat();
        let rel_q = self.zero_ref.conjugate().mul(abs_q).normalized();

        FusedPose {
            device_time_ns,
            quat: abs_q.to_array(),
            euler_deg: abs_q.to_euler_deg(),
            relative_deg: rel_q.to_euler_deg(),
            gyro_rad_s: [gx, gy, gz],
            accel_m_s2: a,
            gyro_bias_rad_s: self.gyro_bias,
            temperature_c,
            calibrated: self.calibrated,
        }
    }

    fn update_zupt_bias(&mut self, g: [f64; 3]) {
        const WIN: usize = 100; // ~100ms at 1000 Hz
        if self.zupt_window.len() >= WIN {
            if let Some(old) = self.zupt_window.pop_front() {
                self.zupt_sum[0] -= old[0];
                self.zupt_sum[1] -= old[1];
                self.zupt_sum[2] -= old[2];
                self.zupt_sq_sum -= old[0] * old[0] + old[1] * old[1] + old[2] * old[2];
            }
        }
        self.zupt_window.push_back(g);
        self.zupt_sum[0] += g[0];
        self.zupt_sum[1] += g[1];
        self.zupt_sum[2] += g[2];
        self.zupt_sq_sum += g[0] * g[0] + g[1] * g[1] + g[2] * g[2];

        if self.zupt_window.len() < WIN {
            return;
        }

        let n = self.zupt_window.len() as f64;
        let mean = [
            self.zupt_sum[0] / n,
            self.zupt_sum[1] / n,
            self.zupt_sum[2] / n,
        ];

        // Guard against constant-speed rotation masquerading as stillness: physical MEMS bias is small (<0.15 rad/s).
        let mean_sq = mean[0] * mean[0] + mean[1] * mean[1] + mean[2] * mean[2];
        if mean_sq > 0.15 * 0.15 {
            return;
        }

        let var = (self.zupt_sq_sum / n - mean_sq).max(0.0);
        let rms_dev = var.sqrt();

        if rms_dev < self.cfg.zupt_std_threshold {
            let alpha = if !self.calibrated {
                self.cal_samples_collected += 1;
                if self.cal_samples_collected >= self.cfg.initial_cal_samples {
                    self.calibrated = true;
                }
                // Running average during initial lock-in
                1.0 / (self.cal_samples_collected.min(100) as f64)
            } else if rms_dev < 0.0045 {
                // Dead-still surface (measured XREAL 1S resting std ≈ 0.0023 rad/s): track thermal drift quickly (~0.5s).
                0.002
            } else {
                // Quiet moment: gentle drift tracking so slow head sway is never absorbed as bias.
                0.0003
            };
            for i in 0..3 {
                self.gyro_bias[i] += alpha * (g[i] - self.gyro_bias[i]);
            }
        }
    }

    /// 6-DOF Madgwick gradient-descent AHRS update with world gravity reference `+Y = (0, 1, 0)`.
    fn madgwick_step_y_up(
        &mut self,
        gx: f64,
        gy: f64,
        gz: f64,
        ax: f64,
        ay: f64,
        az: f64,
        dt: f64,
    ) {
        let Quat { w, x, y, z } = self.q;

        // Rate of change of quaternion from gyroscope: q_dot = 0.5 * q * (0, gx, gy, gz)
        let mut q_dot_w = 0.5 * (-x * gx - y * gy - z * gz);
        let mut q_dot_x = 0.5 * (w * gx + y * gz - z * gy);
        let mut q_dot_y = 0.5 * (w * gy - x * gz + z * gx);
        let mut q_dot_z = 0.5 * (w * gz + x * gy - y * gx);

        // Compute accelerometer feedback only when measurement is sane (~0.2g..3g).
        let a_norm = (ax * ax + ay * ay + az * az).sqrt();
        if a_norm > 2.0 && a_norm < 30.0 {
            let ax = ax / a_norm;
            let ay = ay / a_norm;
            let az = az / a_norm;

            // Objective function f(q) = R^T * [0, 1, 0]^T - a
            let f1 = 2.0 * (x * y + w * z) - ax;
            let f2 = 1.0 - 2.0 * (x * x + z * z) - ay;
            let f3 = 2.0 * (y * z - w * x) - az;

            // Gradient s = J^T * f
            let sw = 2.0 * z * f1 - 2.0 * x * f3;
            let sx = 2.0 * y * f1 - 4.0 * x * f2 - 2.0 * w * f3;
            let sy = 2.0 * x * f1 + 2.0 * z * f3;
            let sz = 2.0 * w * f1 - 4.0 * z * f2 + 2.0 * y * f3;

            let s_norm = (sw * sw + sx * sx + sy * sy + sz * sz).sqrt();
            if s_norm > 1e-12 {
                let scale = self.cfg.beta / s_norm;
                q_dot_w -= scale * sw;
                q_dot_x -= scale * sx;
                q_dot_y -= scale * sy;
                q_dot_z -= scale * sz;
            }
        }

        self.q = Quat {
            w: w + q_dot_w * dt,
            x: x + q_dot_x * dt,
            y: y + q_dot_y * dt,
            z: z + q_dot_z * dt,
        }
        .normalized();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn euler_roundtrip_on_all_three_axes() {
        let q_yaw = Quat::from_axis_angle([0.0, 1.0, 0.0], 30f64.to_radians());
        let e = q_yaw.to_euler_deg();
        assert!((e.yaw - 30.0).abs() < 1e-6);
        assert!(e.pitch.abs() < 1e-6);
        assert!(e.roll.abs() < 1e-6);

        let q_pitch = Quat::from_axis_angle([1.0, 0.0, 0.0], -20f64.to_radians());
        let e = q_pitch.to_euler_deg();
        assert!((e.pitch + 20.0).abs() < 1e-6);
        assert!(e.yaw.abs() < 1e-6);
        assert!(e.roll.abs() < 1e-6);

        let q_roll = Quat::from_axis_angle([0.0, 0.0, 1.0], 15f64.to_radians());
        let e = q_roll.to_euler_deg();
        assert!((e.roll - 15.0).abs() < 1e-6);
        assert!(e.yaw.abs() < 1e-6);
        assert!(e.pitch.abs() < 1e-6);
    }

    #[test]
    fn gravity_initialization_and_madgwick_convergence() {
        // Raw XREAL 1S RDF sensor pitched up +30° (reclined back):
        // upward proper acceleration has ay = -g*cos(30°), az = +g*sin(30°).
        let angle = 30f64.to_radians();
        let accel = [
            0.0f32,
            (-9.81 * angle.cos()) as f32,
            (9.81 * angle.sin()) as f32,
        ];

        let mut fusion = SensorFusion::new(FusionConfig::default());
        let mut pose = fusion.update(1_000_000, [0.0; 3], accel, 30.0);
        for i in 2..=500 {
            pose = fusion.update(i * 1_000_000, [0.0; 3], accel, 30.0);
        }
        assert!(
            (pose.euler_deg.pitch - 30.0).abs() < 0.5,
            "expected pitch ~30°, got {}",
            pose.euler_deg.pitch
        );
        assert!(pose.euler_deg.roll.abs() < 0.5);
    }

    #[test]
    fn integrates_yaw_and_recenters() {
        let mut fusion = SensorFusion::new(FusionConfig::default());
        // Raw RDF sensor: turning left is -gy (becomes +gy in head frame -> +yaw)
        let omega = -(45f64.to_radians() as f32);
        let mut pose = fusion.update(1_000_000, [0.0, omega, 0.0], [0.0, -9.81, 0.0], 30.0);
        for i in 2..=1001 {
            pose = fusion.update(i * 1_000_000, [0.0, omega, 0.0], [0.0, -9.81, 0.0], 30.0);
        }
        assert!(
            (pose.euler_deg.yaw - 45.0).abs() < 1.0,
            "expected yaw ~45°, got {}",
            pose.euler_deg.yaw
        );

        fusion.recenter();
        let after = fusion.update(1002 * 1_000_000, [0.0; 3], [0.0, -9.81, 0.0], 30.0);
        assert!(after.relative_deg.yaw.abs() < 0.2);
    }

    #[test]
    fn zupt_learns_stationary_gyro_bias() {
        let mut fusion = SensorFusion::new(FusionConfig::default());
        // Raw RDF gyro bias -> head frame bias is [x, -y, -z]
        let true_raw_bias = [0.015f32, 0.022, -0.008];
        for i in 1..=600 {
            fusion.update(i * 1_000_000, true_raw_bias, [0.0, -9.81, 0.0], 32.0);
        }
        assert!(fusion.is_calibrated());
        let est = fusion.gyro_bias();
        assert!((est[0] - 0.015).abs() < 0.002, "bias x={}", est[0]);
        assert!((est[1] + 0.022).abs() < 0.002, "bias y={}", est[1]);
        assert!((est[2] - 0.008).abs() < 0.002, "bias z={}", est[2]);
    }
}
