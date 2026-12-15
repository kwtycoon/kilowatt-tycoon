//! The same lake surface drives the renderer, hull and electrical service
//! ledger. Distances are in metres, with the quay at Y=0 and positive Z
//! towards land. The simulation can sample it without a view or a GPU.
use super::WeatherType;
use bevy::prelude::*;

pub const DATUM: f32 = -0.48;
pub const INLET: Vec3 = vec3(0.943, 0.562, -0.275);
pub const CANT: f32 = 18.0_f32.to_radians();
pub const PIVOT: Vec3 = vec3(0., DATUM + 0.15, 1.487);

// A broad roll through the breakwater under three shorter wind waves.
// The shader reads these exact wave numbers, angular rates and amplitudes.
pub const KX: Vec4 = vec4(0.23, -0.87, 1.91, -0.534);
pub const KZ: Vec4 = vec4(0.349, 1.714, 0.779, 3.135);
pub const RATE: Vec4 = vec4(2.025, 4.342, 4.499, 5.585);
pub const HEIGHT: Vec4 = vec4(0.092, 0.031, 0.018, 0.011);

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Waves {
    pub seconds: f32,
    pub strength: f32,
}

impl Default for Waves {
    fn default() -> Self {
        Self {
            seconds: 0.,
            strength: 1.,
        }
    }
}

impl Waves {
    pub fn level(self, p: Vec3) -> f32 {
        let u = ((-p.z - 20.) / 31.).clamp(0., 1.);
        let shelter = 0.6 + 0.4 * u * u * (3. - 2. * u);
        let phase = KX * p.x + KZ * p.z - RATE * self.seconds;
        DATUM
            + self.strength * shelter * HEIGHT.dot(Vec4::from_array(phase.to_array().map(f32::sin)))
    }

    /// Sample five patches on the waterplane so a long swell lifts the
    /// launch and a short one mostly passes beneath it. Rotate about the
    /// buoyancy centre. Positive trim raises the bow (local -Z).
    pub fn hull(self, flat: Transform, free: f32, throttle: Vec3) -> Transform {
        let at = |x, z| self.level(flat.transform_point(PIVOT + vec3(x, 0., z))) - DATUM;
        let [bow, aft] = [at(0., -1.814), at(0., 1.814)];
        let [port, starboard] = [at(-0.814, 0.), at(0.814, 0.)];
        let level = 0.32 * at(0., 0.) + 0.18 * (bow + aft) + 0.16 * (port + starboard);
        let slope = vec2((bow - aft) / 3.628, (starboard - port) / 1.628);
        let tilt = (slope * (0.72 + 0.12 * free)).clamp_length_max(0.021 + 0.022 * free);
        let roll = Quat::from_rotation_x(tilt.x + throttle.x * free)
            * Quat::from_rotation_z(tilt.y + throttle.z * free);
        let heave = (0.88 + 0.08 * free) * level + throttle.y * free;
        let mut body = flat;
        body.translation += flat.rotation * (PIVOT - roll * PIVOT) + Vec3::Y * heave;
        body.rotation *= roll;
        body
    }
}

#[derive(Clone, Copy, Default, Debug, serde::Serialize, serde::Deserialize)]
pub struct Lake {
    pub previous: Waves,
    pub now: Waves,
    // The player can slow the clock when following someone on foot.
    // A longer view of the same session must not multiply its service bill.
    exposure: f32,
}

impl Lake {
    pub fn advance(&mut self, simulated: f32, displayed: f32, weather: WeatherType) {
        self.previous = self.now;
        self.exposure = simulated;
        if simulated <= 0. || displayed <= 0. {
            return;
        }
        let strength = match weather {
            WeatherType::Heatwave => 0.64,
            WeatherType::Sunny => 1.,
            WeatherType::Overcast => 1.17,
            WeatherType::Cold => 1.09,
            WeatherType::Rainy => 1.49,
        };
        self.now.seconds += displayed;
        self.now.strength += (strength - self.now.strength) * (1. - (-simulated * 1.5).exp());
    }

    /// Vertical travel of the strain relief between two water samples.
    /// Resolve reversals inside a slow frame, and meter only the connected
    /// fraction of the last tick. The shore end is fixed at the quay.
    pub fn flex_metres(&self, berth: Transform, boot: Vec3, fraction: f32) -> f32 {
        let fraction = fraction.clamp(0., 1.);
        let elapsed = self.now.seconds - self.previous.seconds;
        if self.exposure <= 0. || elapsed <= 0. || fraction <= 0. {
            return 0.;
        }
        let position = |waves: Waves| {
            let hull = waves.hull(berth, 0., Vec3::ZERO);
            hull.transform_point(boot).y
        };
        let n = (elapsed * fraction * 60.).ceil().max(1.) as usize;
        let mut prior = position(self.previous);
        let mut metres = 0.;
        for i in 1..=n {
            let u = fraction * i as f32 / n as f32;
            let y = position(Waves {
                seconds: self.previous.seconds + elapsed * u,
                strength: self.previous.strength.lerp(self.now.strength, u),
            });
            metres += (y - prior).abs();
            prior = y;
        }
        metres * self.exposure / elapsed
    }
}

pub fn berth(x: i32, y: i32, width: i32, height: i32) -> Transform {
    // Same four metre grid as the 3D world. All marina slips face land.
    Transform::from_xyz(
        (2 * x + 1 - width) as f32 * 2.,
        0.,
        (height - 2 * y - 1) as f32 * 2.,
    )
    .with_rotation(Quat::from_rotation_y(std::f32::consts::PI))
}

pub fn boot(dc: bool, rated_kw: f32) -> Vec3 {
    // Cable exit from the moulded grip, in boat-local metres. The live
    // geometry test checks each of the five profiles against the GPU mesh.
    let (height, depth, length) = if !dc {
        (0.110, 0.145, 0.141)
    } else if rated_kw > 150. {
        (0.132, 0.199, 0.166)
    } else {
        (0.122, 0.177, 0.166)
    };
    let nose = vec3(0., -height, depth - 0.019)
        + Quat::from_rotation_x(-12_f32.to_radians()) * (Vec3::NEG_Y * length);
    INLET + Quat::from_rotation_y(std::f32::consts::FRAC_PI_2) * Quat::from_rotation_x(-CANT) * nose
}
