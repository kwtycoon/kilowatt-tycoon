//! Breakable wind slab above the front lip of the charging canopy. All
//! pieces use the same seam and surface functions. Before the release
//! there should be a single continuous snowpack across the sign.
use super::*;

pub(in crate::live) fn cornice(x: f32, width: f32) -> Mesh {
    let mut snow = Surface::default();
    let contour = |u: f32, v: f32| {
        let local = vec2(u + x, v);
        let seam =
            0.144 * mountain::noise(local * vec2(1.46, 4.2)) + 0.054 * (v * 27. + x + u).sin();
        let edge = 0.051 * mountain::noise(local * 3.) + 0.023 * ((u + x) * 20.).sin();
        let along = u + seam;
        let front = v + edge;
        let crown = 1. - 0.329 * (v * 1.428).powi(4);
        let strength = (1. - ((x + u) * 0.204).powi(2)).max(0.15);
        let grain = 0.074 * mountain::noise(local * 2.6) + 0.028 * mountain::noise(local * 8.5);
        let base = -0.204 - v * 0.136 + 0.018 * (v * 14. + 3. * (x + u)).sin();
        [
            vec3(along, base, front),
            vec3(
                along,
                base + 0.062 + strength * (0.509 * crown + grain),
                front,
            ),
        ]
    };
    let w = width * 0.5;
    let x_at = |i| -w + width * i as f32 / 6.;
    let z_at = |j| -0.7 + 1.4 * j as f32 / 10.;
    let point = |i, j| contour(x_at(i), z_at(j));
    let side = linear(0xe2edf9);
    let top = linear(SNOW);
    for i in 0..6 {
        for j in 0..10 {
            let [a, aa] = point(i, j);
            let [b, bb] = point(i, j + 1);
            let [c, cc] = point(i + 1, j + 1);
            let [d, dd] = point(i + 1, j);
            snow.quad([aa, bb, cc, dd], [top; 4]);
            snow.quad([d, c, b, a], [side; 4]);
            if i == 0 {
                snow.quad([aa, a, b, bb], [top, side, side, top]);
            }
            if i == 5 {
                snow.quad([cc, c, d, dd], [top, side, side, top]);
            }
            if j == 0 {
                snow.quad([dd, d, a, aa], [top, side, side, top]);
            }
            if j == 9 {
                snow.quad([bb, b, c, cc], [top, side, side, top]);
            }
        }
    }
    snow.blended(2.5, 0.55)
}
