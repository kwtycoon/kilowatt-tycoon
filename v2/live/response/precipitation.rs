//! Rain and wind-blown flurries in metres. The site's effective temperature
//! is the same one consulted for cold-weather charging. Points are stable
//! in the world when the player orbits or pauses for a photo.
use super::{Plume, Scene, unit};
use bevy::prelude::*;
use kilowatt_tycoon::{
    helpers::SiteProjection,
    resources::{SiteGrid, SiteState, Weather, WeatherType},
};

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Rain,
    Snow,
}

fn precipitation(condition: WeatherType, temperature: f32) -> Option<Kind> {
    match condition {
        WeatherType::Cold | WeatherType::Rainy if temperature <= 32. => Some(Kind::Snow),
        WeatherType::Rainy => Some(Kind::Rain),
        _ => None,
    }
}

// Cut the particles at each purchased canopy. Include the filled section
// between paired modules so a dry aisle remains dry underneath its roof.
fn covered(grid: &SiteGrid, (x, y): (i32, i32)) -> bool {
    if grid.photovoltaic_canopies.is_empty() {
        return false;
    }
    let roof = |i| grid.canopy_covering_tile(i, y).is_some();
    roof(x) || (roof(x - 1) && roof(x + 1))
}

pub(super) fn draw(
    particles: &mut Plume,
    scene: &Scene,
    site: &SiteState,
    weather: &Weather,
    eye: &GlobalTransform,
    time: f32,
) {
    let temp = weather.temperature_for(site.archetype.location());
    let Some(kind) = precipitation(weather.current_weather, temp) else {
        return;
    };
    let inverse = eye.rotation().inverse();
    let look = eye.rotation() * Vec3::NEG_Z;
    let here = eye.translation();
    // Distant views use the cloud and fog rig. Keep the marks off the
    // overview and avoid generating translucent quads that cover no pixels.
    if here.y > 44. {
        return;
    }
    let origin = here.xz() + 12. * look.xz();
    let map = SiteProjection {
        center: scene.center,
    };
    let offset = site.world_offset();
    let covered_bays = (site.archetype == kilowatt_tycoon::resources::SiteArchetype::Frostpeak)
        .then(|| {
            super::terrain::shelters(|i, j| map.scene(SiteGrid::grid_to_world(i, j) + offset, 0.))
        });
    let storm = kind == Kind::Rain;
    let velocity = if storm {
        vec3(1.55, -10., 0.66)
    } else {
        vec3(0.61, -1.46, 0.28)
    };
    let projected = (inverse * velocity).truncate();
    let tilt = (-projected.x).atan2(projected.y);
    let length = projected.length() * 0.040;
    let ground = 0.06;
    const WIDTH: f32 = 48.;
    const HEIGHT: f32 = 17.;
    for n in 0..3200 {
        let seed = 1 + n * 29;
        let factor = 0.68 + unit(seed) * 0.56;
        let age = (unit(seed + 1) + time * (-velocity.y * factor / HEIGHT)).fract();
        let mut horizontal = vec2(unit(seed + 2), unit(seed + 3)) * WIDTH
            + age * (HEIGHT / -velocity.y) * velocity.xz();
        if !storm {
            let (s, c) = (time * 1.63 + n as f32).sin_cos();
            horizontal += vec2(s, c) * 0.31;
        }
        // Periodic wrapping moves the *boundary*, not the drops. The
        // visible field has no camera-locked movement or per-frame RNG.
        horizontal -= ((horizontal - origin) / WIDTH).round() * WIDTH;
        let p = vec3(horizontal.x, ground + HEIGHT * (1. - age), horizontal.y);
        let ray = p - here;
        let depth = look.dot(ray);
        if !(1.65..34.).contains(&depth) || ray.length_squared() > 1.98 * depth * depth {
            continue;
        }
        if p.y < 5.2
            && covered_bays
                .as_ref()
                .is_some_and(|deck| deck.iter().any(|r| r.covers(p)))
        {
            continue;
        }
        if p.y < 5. && covered(&site.grid, SiteGrid::world_to_grid(map.world(p) - offset)) {
            continue;
        }
        let fade = ((depth - 1.65) * 0.42).clamp(0., 1.) * ((34. - depth) * 0.06).clamp(0., 1.);
        if storm {
            particles.add(
                2,
                p,
                vec2(0.010 + depth * 0.0011, length * factor),
                tilt,
                [0.91, 1.13, 1.33, 0.36 * fade],
            );
            if p.y < 0.44 {
                // Brief glints of spray where a drop hits the road.
                particles.add(
                    2,
                    vec3(p.x, ground, p.z),
                    vec2(0.19, 0.057),
                    0.,
                    [1.23, 1.31, 1.45, fade * 0.54],
                );
            }
        } else if n % 2 == 0 {
            particles.add(
                2,
                p,
                Vec2::splat(0.049 * factor + 0.0017 * depth),
                tilt,
                [1.25, 1.35, 1.56, fade * 0.73],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kilowatt_tycoon::resources::SiteArchetype;

    #[test]
    fn a_cold_rain_freezes_in_the_northeast_and_at_the_resort() {
        let weather = Weather {
            current_weather: WeatherType::Rainy,
            temperature_f: 65.,
            ..default()
        };
        for &site in SiteArchetype::all_variants() {
            let kind = precipitation(
                weather.current_weather,
                weather.temperature_for(site.location()),
            );
            let snowy = matches!(site, SiteArchetype::GasStation | SiteArchetype::Frostpeak);
            assert_eq!(kind == Some(Kind::Snow), snowy);
            assert_eq!(kind == Some(Kind::Rain), !snowy);
        }
        assert!(precipitation(WeatherType::Sunny, 30.).is_none());
        assert!(precipitation(WeatherType::Heatwave, 99.).is_none());
    }
}
