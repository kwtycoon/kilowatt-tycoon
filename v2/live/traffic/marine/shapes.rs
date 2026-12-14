//! Fair surfaces, bent tubing, and formed plates. Built once at startup.
//! Each finish has a single vertex/index buffer shared by the fleet.
use super::*;
use bevy::{asset::RenderAssetUsages, mesh::Indices, render::render_resource::PrimitiveTopology};

#[derive(Default)]
pub(super) struct Surface {
    pub points: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    pub triangles: Vec<u32>,
}

#[derive(Default)]
pub(super) struct Yard(pub [Surface; FINISHES]);

impl Surface {
    pub fn bake(self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.points)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_indices(Indices::U32(self.triangles))
    }

    fn start(&self) -> u32 {
        self.points.len() as u32
    }

    fn vertex(&mut self, p: Vec3, normal: Vec3, tint: Vec3) {
        self.points.push(p.to_array());
        self.normals.push(normal.to_array());
        self.colors.push(tint.extend(1.).to_array());
    }

    fn join(&mut self, first: u32, count: u32, closed: bool) {
        for n in 0..if closed { count } else { count - 1 } {
            let a = first + n;
            let b = first + (n + 1) % count;
            self.triangles
                .extend([a, b, a + count, b, b + count, a + count]);
        }
    }

    fn cap(&mut self, ring: &[Vec3], normal: Vec3, tint: Vec3, reverse: bool) {
        let start = self.start();
        for &p in ring {
            self.vertex(p, normal, tint);
        }
        for n in 1..ring.len() as u32 - 1 {
            let i = start + n;
            self.triangles.extend(if reverse {
                [start, i + 1, i]
            } else {
                [start, i, i + 1]
            });
        }
    }
}

fn linear(rgb: u32) -> Vec3 {
    let c = Color::srgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8).to_linear();
    vec3(c.red, c.green, c.blue)
}

impl Yard {
    /// A single smooth surface between two hard creases. Tangents follow
    /// the analytic section rather than the diagonals of the triangles.
    pub fn patch(
        &mut self,
        (slot, rgb): Finish,
        [nu, nv]: [usize; 2],
        out: Vec3,
        eval: impl Fn(f32, f32) -> Vec3,
    ) {
        let m = &mut self.0[slot];
        let tint = linear(rgb);
        let out = out.normalize();
        let reverse = (eval(0.51, 0.5) - eval(0.49, 0.5))
            .cross(eval(0.5, 0.51) - eval(0.5, 0.49))
            .dot(out)
            < 0.;
        let n = (nu + 1) as u32;
        for j in 0..=nv {
            let v = j as f32 / nv as f32;
            let start = m.start();
            for i in 0..=nu {
                let u = (if reverse { nu - i } else { i }) as f32 / nu as f32;
                let a = eval((u + 0.0008).min(1.), v) - eval((u - 0.0008).max(0.), v);
                let b = eval(u, (v + 0.0008).min(1.)) - eval(u, (v - 0.0008).max(0.));
                let normal = if reverse { b.cross(a) } else { a.cross(b) };
                m.vertex(eval(u, v), normal.normalize_or(out), tint);
            }
            if j > 0 {
                m.join(start - n, n, false);
            }
        }
    }

    /// A rolled rectangular section. 'round' is the plan radius of
    /// the largest face, independent of the small bevel through its depth.
    pub fn panel(&mut self, (slot, rgb): Finish, at: Vec3, size: Vec3, round: f32, q: Quat) {
        let half = size * 0.5;
        let xyz = [q * Vec3::X, q * Vec3::Y, q * Vec3::Z];
        let k = if half.x < half.y && half.x < half.z {
            0
        } else if half.y < half.z {
            1
        } else {
            2
        };
        let u = (k + 1) % 3;
        let v = (k + 2) % 3;
        let (a, b, axis) = (xyz[u], xyz[v], xyz[k]);
        let depth = half[k];
        let r = round.min(half[u].min(half[v]) * 0.97);
        let bevel = (depth * 0.89).min(r * 0.82);
        let surface = &mut self.0[slot];
        let tint = linear(rgb);
        let steps = if r > 0.022 { 4 } else { 2 };
        let mut plan = Vec::with_capacity((steps + 1) * 4);
        for corner in 0..4 {
            let x = if corner == 0 || corner == 3 { 1. } else { -1. };
            let y = if corner < 2 { 1. } else { -1. };
            let origin = at + a * (x * (half[u] - r)) + b * (y * (half[v] - r));
            for i in 0..=steps {
                let angle = (corner as f32 + i as f32 / steps as f32) * FRAC_PI_2;
                let (sin, cos) = angle.sin_cos();
                plan.push((origin, a * cos + b * sin));
            }
        }
        let n = plan.len() as u32;
        for (j, (d, offset, tilt)) in [
            (-depth, bevel, -1.),
            (-depth + bevel, 0., 0.),
            (depth - bevel, 0., 0.),
            (depth, bevel, 1.),
        ]
        .into_iter()
        .enumerate()
        {
            let start = surface.start();
            for &(p, radial) in &plan {
                let point = p + radial * (r - offset) + axis * d;
                let normal = if tilt == 0. {
                    radial
                } else {
                    (radial * 0.21 + axis * tilt).normalize()
                };
                surface.vertex(point, normal, tint);
            }
            if j > 0 {
                surface.join(start - n, n, true);
            }
            if j == 0 || j == 3 {
                for i in 1..n - 1 {
                    let a = start + i;
                    surface.triangles.extend(if j == 0 {
                        [start, a + 1, a]
                    } else {
                        [start, a, a + 1]
                    });
                }
            }
        }
    }

    pub fn pad(&mut self, f: Finish, at: Vec3, size: Vec3, r: f32) {
        self.panel(f, at, size, r, Quat::IDENTITY);
    }

    /// Carry a cross section through every bend using the previous
    /// transverse vector. This keeps highlights continuous around rails.
    pub fn sweep(
        &mut self,
        (slot, rgb): Finish,
        stations: &[(Vec3, f32)],
        sides: usize,
        caps: bool,
    ) {
        let surface = &mut self.0[slot];
        let tint = linear(rgb);
        let mut tangent = (stations[1].0 - stations[0].0).normalize_or(Vec3::Y);
        let mut cross = tangent.any_orthonormal_vector();
        let mut ring = Vec::with_capacity(sides);
        let sides = sides as u32;
        let start = surface.points.len();
        for (i, &(p, r)) in stations.iter().enumerate() {
            let (lo, r0) = stations[i.saturating_sub(1)];
            let (hi, r1) = stations[(i + 1).min(stations.len() - 1)];
            let step = hi - lo;
            tangent = step.normalize_or(tangent);
            cross = (cross - tangent * cross.dot(tangent))
                .normalize_or(tangent.any_orthonormal_vector());
            let up = tangent.cross(cross);
            let slope = (r0 - r1) / step.length().max(1e-5);
            ring.clear();
            let first = surface.start();
            for i in 0..sides {
                let (s, c) = (TAU * i as f32 / sides as f32).sin_cos();
                let radial = cross * c + up * s;
                let pos = p + radial * r;
                surface.vertex(pos, (radial + tangent * slope).normalize(), tint);
                ring.push(pos);
            }
            if i > 0 {
                surface.join(first - sides, sides, true);
            }
        }
        // Duplicate hard ends only after all side strips have been joined.
        if caps {
            surface.cap(&ring, tangent, tint, false);
            for (p, v) in ring.iter_mut().zip(&surface.points[start..]) {
                *p = Vec3::from_array(*v);
            }
            let normal = (stations[0].0 - stations[1].0).normalize_or(-tangent);
            surface.cap(&ring, normal, tint, true);
        }
    }

    pub fn tube(&mut self, f: Finish, a: Vec3, b: Vec3, r: f32) {
        self.sweep(f, &[(a, r), (b, r)], if r >= 0.02 { 18 } else { 10 }, true);
    }

    pub fn rail(&mut self, f: Finish, p: &[Vec3], r: f32) {
        let stations: Vec<_> = p.iter().map(|&v| (v, r)).collect();
        self.sweep(f, &stations, if r >= 0.01 { 10 } else { 6 }, false);
    }

    pub fn hoop(&mut self, f: Finish, at: Vec3, normal: Vec3, r: f32, wire: f32) {
        let u = normal.any_orthonormal_vector();
        let v = normal.cross(u);
        let n = if r > 0.09 { 40 } else { 20 };
        let ring: Vec<_> = (0..=n)
            .map(|i| {
                let (s, c) = (TAU * i as f32 / n as f32).sin_cos();
                at + (u * s + v * c) * r
            })
            .collect();
        self.rail(f, &ring, wire);
    }
}
