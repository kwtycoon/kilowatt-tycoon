//! Bodies are built once, then shared as one mesh per surface finish.
//! Horizontal sections run from nose to tail, with rounded plan corners.
use super::*;
use bevy::{asset::RenderAssetUsages, mesh::Indices, render::render_resource::PrimitiveTopology};

mod weather;
pub(super) use weather::Exposure;

// Each face repeats the same byte colors. Use Bevy's exact transfer
// function once per possible channel instead of three powers per vertex.
fn vertex_color(hex: u32) -> [f32; 4] {
    static LINEAR: std::sync::LazyLock<[f32; 256]> = std::sync::LazyLock::new(|| {
        std::array::from_fn(|i| Color::srgb_u8(i as u8, 0, 0).to_linear().red)
    });
    let [_, r, g, b] = hex.to_be_bytes();
    [
        LINEAR[r as usize],
        LINEAR[g as usize],
        LINEAR[b as usize],
        1.,
    ]
}

#[test]
fn byte_colors_match_bevy() {
    for r in 0..=u8::MAX {
        let [g, b] = [r.reverse_bits(), !r];
        let color = Color::srgb_u8(r, g, b).to_linear();
        assert_eq!(
            vertex_color(u32::from_be_bytes([0, r, g, b])),
            [color.red, color.green, color.blue, 1.]
        );
    }
}

#[derive(Default)]
struct Surface {
    points: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    triangles: Vec<u32>,
    uv: Vec<[f32; 2]>,
    tangents: Vec<[f32; 4]>,
}
pub(super) const TRIM: usize = 12;
#[derive(Default)]
pub(super) struct Kit([Surface; TRIM + 1]);
pub(super) type Model = Vec<(Handle<Mesh>, usize)>;

impl Kit {
    pub(super) fn shift(&mut self, by: Vec3) {
        for point in self.0.iter_mut().flat_map(|s| &mut s.points) {
            *point = (Vec3::from(*point) + by).to_array();
        }
    }

    pub(super) fn bake(self, meshes: &mut Assets<Mesh>) -> Model {
        self.0
            .into_iter()
            .enumerate()
            .filter(|(_, s)| !s.points.is_empty())
            .map(|(slot, s)| {
                let mut mesh = Mesh::new(
                    PrimitiveTopology::TriangleList,
                    RenderAssetUsages::RENDER_WORLD,
                )
                .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, s.points)
                .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, s.normals)
                .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, s.colors)
                .with_inserted_indices(Indices::U32(s.triangles));
                if !s.uv.is_empty() {
                    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, s.uv);
                }
                if !s.tangents.is_empty() {
                    mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, s.tangents);
                }
                (meshes.add(mesh), slot)
            })
            .collect()
    }
    /// Pixel rectangles in the local fleet atlas, authored in tools/vehicle-trim.mjs.
    pub(super) fn graphic(&mut self, p: Vec3, n: Vec3, d: Vec2, [x, y, w, h]: [u16; 4]) {
        let right = Vec3::Y.cross(n) * d.x * 0.5;
        let up = Vec3::Y * d.y * 0.5;
        self.quad(
            (TRIM, 0xffffff),
            [
                p - right - up,
                p + right - up,
                p + right + up,
                p - right + up,
            ],
        );
        self.0[TRIM].uv.extend(
            [[x, y + h], [x + w, y + h], [x + w, y], [x, y]]
                .map(|[u, v]| [f32::from(u) / 2048., f32::from(v) / 1024.]),
        );
    }

    // Side panel cut to hug the opening instead of hiding the top of the wheel.
    pub(super) fn wing(&mut self, f: Finish, x: f32, r: f32, z: f32, top: f32) {
        let at = |i| {
            let (s, c) = ((i as f32 / 32. - 0.5) * PI).sin_cos();
            let radius = r + 0.036;
            vec3(x, r + radius * c, z + radius * s)
        };
        for i in 0..32 {
            let a = at(i);
            let b = at(i + 1);
            let mut pts = [a, vec3(x, top, a.z), vec3(x, top, b.z), b];
            if x < 0. {
                pts.swap(1, 3);
            }
            self.quad(f, pts);
        }
    }
    pub(super) fn quad(&mut self, (slot, hex): Finish, p: [Vec3; 4]) {
        let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
        if n == Vec3::ZERO {
            return;
        }
        let s = &mut self.0[slot];
        let i = s.points.len() as u32;
        s.points.extend(p.map(|v| v.to_array()));
        s.normals.extend([n.to_array(); 4]);
        s.colors.extend([vertex_color(hex); 4]);
        s.triangles.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
    }
    fn shell(&mut self, f: Finish, rings: &[Vec<Vec3>]) {
        for pair in rings.windows(2) {
            for i in 0..pair[0].len() {
                let j = (i + 1) % pair[0].len();
                self.quad(f, [pair[0][i], pair[0][j], pair[1][j], pair[1][i]]);
            }
        }
        for (end, cap) in [(&rings[0], false), (rings.last().unwrap(), true)] {
            let c = end.iter().sum::<Vec3>() / end.len() as f32;
            for i in (0..end.len()).step_by(2) {
                let mut pts = [
                    c,
                    end[i],
                    end[(i + 1) % end.len()],
                    end[(i + 2) % end.len()],
                ];
                if !cap {
                    pts.swap(1, 3)
                }
                self.quad(f, pts);
            }
        }
    }
}
impl Surface {
    fn vertex(&mut self, p: Vec3, n: Vec3, hex: u32) {
        self.points.push(p.to_array());
        self.normals.push(n.to_array());
        self.colors.push(vertex_color(hex));
    }
    fn join(&mut self, n: u32) {
        let base = self.points.len() as u32 - 2 * n;
        for i in 0..n {
            let a = base + i;
            let b = base + (i + 1) % n;
            self.triangles.extend([a, b, b + n, a, b + n, a + n]);
        }
    }
}

impl Kit {
    // Each ring has shared, analytical normals around its perimeter. Average
    // the slope along each meridian, preserving the highlight through the
    // rolled lip of a stamped panel without rounding the central flat.
    fn smooth(
        &mut self,
        (slot, hex): Finish,
        rings: &[Vec<Vec3>],
        tangents: &[Vec3],
        closed: bool,
    ) {
        let s = &mut self.0[slot];
        let n = tangents.len() as u32;
        for (row, pts) in rings.iter().enumerate() {
            let previous = &rings[row.saturating_sub(1)];
            let next = &rings[(row + 1).min(rings.len() - 1)];
            for (i, &p) in pts.iter().enumerate() {
                let axis =
                    (next[i] - p).normalize_or_zero() + (p - previous[i]).normalize_or_zero();
                let normal = tangents[i].cross(axis).normalize();
                s.vertex(p, normal, hex);
            }
            if row > 0 {
                s.join(n)
            }
        }
        if !closed {
            return;
        }
        for (ring, sign) in [(&rings[0], -1.), (rings.last().unwrap(), 1.)] {
            let c = ring.iter().sum::<Vec3>() / n as f32;
            let normal = (ring[0] - c).cross(ring[(n / 4) as usize] - c).normalize() * sign;
            let first = s.points.len() as u32;
            s.vertex(c, normal, hex);
            for &p in ring {
                s.vertex(p, normal, hex);
            }
            for i in 0..n {
                let a = first + i + 1;
                let b = first + 1 + (i + 1) % n;
                s.triangles.extend(if sign > 0. {
                    [first, a, b]
                } else {
                    [first, b, a]
                });
            }
        }
    }
    fn form(
        &mut self,
        f: Finish,
        origin: Vec3,
        q: Quat,
        sections: &[(f32, f32, f32, f32, f32)],
        closed: bool,
    ) {
        let radius = sections.iter().map(|s| s.4).fold(0., f32::max);
        let steps = if radius == 0. {
            0
        } else if radius < 0.021 {
            2
        } else if radius < 0.057 {
            4
        } else {
            8
        };
        let mut outline = vec![];
        let mut tangent = vec![];
        for (corner, (sx, sz)) in [(1., -1.), (-1., -1.), (-1., 1.), (1., 1.)]
            .into_iter()
            .enumerate()
        {
            for k in 0..=steps {
                let (s, c) =
                    ((corner as f32 + k as f32 / steps.max(1) as f32) * PI * 0.5).sin_cos();
                outline.push((sx, sz, c, -s));
                tangent.push(q * vec3(-s, 0., -c));
            }
        }
        let rings: Vec<Vec<_>> = sections
            .iter()
            .map(|&(y, width, z0, z1, r)| {
                let r = r.min(width * 0.492).min((z1 - z0) * 0.492);
                outline
                    .iter()
                    .map(|&(x, z, nx, nz)| {
                        origin
                            + q * vec3(
                                (width * 0.5 - r) * x + nx * r,
                                y,
                                (z0 + z1) * 0.5 + ((z1 - z0) * 0.5 - r) * z + nz * r,
                            )
                    })
                    .collect()
            })
            .collect();
        if steps == 0 {
            self.shell(f, &rings)
        } else {
            self.smooth(f, &rings, &tangent, closed)
        }
    }
    // Sections are (elevation, width, front, rear, corner radius).
    pub(super) fn body(&mut self, f: Finish, s: &[(f32, f32, f32, f32, f32)]) {
        self.form(f, Vec3::ZERO, Quat::IDENTITY, s, true)
    }
    pub(super) fn cushion(&mut self, f: Finish, center: Vec3, d: Vec3, r: f32, q: Quat) {
        let h = d.y * 0.5;
        let r = r.min(d.x.min(d.z) * 0.489);
        if r < 0.004 {
            self.form(
                f,
                center,
                q,
                &[
                    (-h, d.x, -d.z * 0.5, d.z * 0.5, r),
                    (h, d.x, -d.z * 0.5, d.z * 0.5, r),
                ],
                true,
            );
            return;
        }
        let b = (r * 0.65).min(h * 0.82).min(0.052);
        let sections = [
            (-h, b),
            (-h + 0.29 * b, b * 0.29),
            (-h + b, 0.),
            (h - b, 0.),
            (h - 0.29 * b, b * 0.29),
            (h, b),
        ]
        .map(|(y, l)| (y, d.x - l * 2., -d.z * 0.5 + l, d.z * 0.5 - l, r - l));
        self.form(f, center, q, &sections, true)
    }
    pub(super) fn panel(&mut self, f: Finish, p: Vec3, d: Vec3, r: f32) {
        self.cushion(f, p, d, r, Quat::IDENTITY)
    }
    /// Rolled side stamping, dimensions in world axes.
    pub(super) fn side(&mut self, f: Finish, p: Vec3, d: Vec3, r: f32) {
        self.cushion(
            f,
            p,
            vec3(d.y, d.x, d.z),
            r,
            Quat::from_rotation_z(PI * 0.5),
        )
    }
    /// Front or rear lens, grille or trim.
    pub(super) fn face(&mut self, f: Finish, p: Vec3, d: Vec3, r: f32) {
        self.cushion(
            f,
            p,
            vec3(d.x, d.z, d.y),
            r,
            Quat::from_rotation_x(PI * 0.5),
        )
    }
    /// Continuous injection-moulded rim around a real opening, facing +Z.
    /// Profile rings run up the outside, across the lip and back inside.
    pub(super) fn bezel(
        &mut self,
        finish: Finish,
        center: Vec3,
        profile: &[(f32, f32, f32, f32)],
        steps: usize,
        closed: bool,
    ) {
        let mut tangent = Vec::with_capacity((steps + 1) * 4);
        let mut outline = Vec::with_capacity((steps + 1) * 4);
        for (i, (sx, sy)) in [(1., 1.), (-1., 1.), (-1., -1.), (1., -1.)]
            .into_iter()
            .enumerate()
        {
            for j in 0..=steps {
                let (s, c) = ((i as f32 + j as f32 / steps as f32) * PI * 0.5).sin_cos();
                tangent.push(vec3(-s, c, 0.));
                outline.push((sx, sy, c, s));
            }
        }
        let rings: Vec<_> = profile
            .iter()
            .map(|&(z, w, h, r)| {
                outline
                    .iter()
                    .map(|&(sx, sy, c, s)| {
                        center + vec3(sx * (0.5 * w - r) + r * c, sy * (0.5 * h - r) + r * s, z)
                    })
                    .collect()
            })
            .collect();
        self.smooth(finish, &rings, &tangent, closed);
    }
    // Profile in local (axial distance, radius) coordinates.
    pub(super) fn lathe(
        &mut self,
        f: Finish,
        center: Vec3,
        axis: Vec3,
        profile: &[(f32, f32)],
        n: usize,
        closed: bool,
    ) {
        let rot = Quat::from_rotation_arc(Vec3::Y, axis.normalize());
        let mut radial = Vec::with_capacity(n);
        let mut tangent = Vec::with_capacity(n);
        for i in 0..n {
            let (s, c) = (TAU * i as f32 / n as f32).sin_cos();
            radial.push(rot * vec3(c, 0., -s));
            tangent.push(rot * vec3(-s, 0., -c));
        }
        let rings: Vec<Vec<_>> = profile
            .iter()
            .map(|&(h, r)| radial.iter().map(|&d| center + axis * h + d * r).collect())
            .collect();
        self.smooth(f, &rings, &tangent, closed)
    }
    pub(super) fn hoop(&mut self, f: Finish, center: Vec3, axis: Vec3, r: f32, wall: f32) {
        let p: Vec<_> = (0..=8)
            .map(|i| {
                let (s, c) = (TAU * i as f32 / 8.).sin_cos();
                (s * wall, r + c * wall)
            })
            .collect();
        self.lathe(f, center, axis, &p, 36, false)
    }
    pub(super) fn block(&mut self, f: Finish, p: Vec3, d: Vec3) {
        self.panel(f, p, d, 0.)
    }
    pub(super) fn beam(&mut self, f: Finish, start: Vec3, end: Vec3, w: f32, t: f32) {
        let axis = end - start;
        let h = axis.length() * 0.5;
        self.form(
            f,
            (start + end) * 0.5,
            Quat::from_rotation_arc(Vec3::Y, axis.normalize()),
            &[
                (-h, w, -t * 0.5, t * 0.5, 0.),
                (h, w, -t * 0.5, t * 0.5, 0.),
            ],
            true,
        )
    }
    pub(super) fn tube(&mut self, f: Finish, start: Vec3, end: Vec3, r: f32) {
        let axis = end - start;
        let n = if r > 0.083 {
            32
        } else if r > 0.028 {
            16
        } else {
            8
        };
        self.lathe(
            f,
            start,
            axis.normalize(),
            &[(0., r), (axis.length(), r)],
            n,
            true,
        );
    }
    pub(super) fn arc(
        &mut self,
        f: Finish,
        x: f32,
        center: Vec2,
        r: f32,
        width: f32,
        thickness: f32,
    ) {
        // Sweep a rolled-edge section. Smooth normals follow the changing
        // radius, eliminating the striped highlights of faceted wheel arches.
        let s = &mut self.0[f.0];
        let roll = width.min(thickness) * 0.29;
        let profile: Vec<_> = [(1., 1.), (-1., 1.), (-1., -1.), (1., -1.)]
            .into_iter()
            .enumerate()
            .flat_map(|(corner, (dx, dy))| {
                (0..3).map(move |i| {
                    let angle = (corner as f32 + i as f32 * 0.5) * PI * 0.5;
                    let (b, a) = angle.sin_cos();
                    (
                        x + (width * 0.5 - roll) * dx + roll * a,
                        r + (thickness * 0.5 - roll) * dy + roll * b,
                        a,
                        b,
                    )
                })
            })
            .collect();
        let steps = 32;
        let count = profile.len() as u32;
        for i in 0..=steps {
            let (sin, cos) = (-1.47 + 2.94 * i as f32 / steps as f32).sin_cos();
            let radial = vec3(0., cos, sin);
            let origin = vec3(0., center.x, center.y);
            for &(px, pr, nx, nr) in &profile {
                s.vertex(
                    origin + Vec3::X * px + radial * pr,
                    Vec3::X * nx + radial * nr,
                    f.1,
                );
            }
            if i > 0 {
                s.join(count);
            }
        }
        // Separate normals at the cut ends of the stamped panel.
        for side in SIDES {
            let (sin, cos) = (side * 1.47).sin_cos();
            let first = s.points.len() as u32;
            let normal = vec3(0., -sin, cos) * side;
            for &(px, pr, _, _) in &profile {
                s.vertex(
                    vec3(px, center.x + cos * pr, center.y + sin * pr),
                    normal,
                    f.1,
                );
            }
            for i in 1..count - 1 {
                let a = first + i;
                s.triangles.extend(if side > 0. {
                    [first, a, a + 1]
                } else {
                    [first, a + 1, a]
                });
            }
        }
    }
    #[cfg(test)]
    pub(super) fn vertices(&self) -> impl Iterator<Item = Vec3> + '_ {
        self.0
            .iter()
            .flat_map(|s| s.points.iter().copied().map(Vec3::from))
    }
    #[cfg(test)]
    pub(super) fn triangles(&self) -> impl Iterator<Item = [Vec3; 3]> + '_ {
        self.0.iter().flat_map(|s| {
            s.triangles
                .as_chunks::<3>()
                .0
                .iter()
                .map(move |ids| ids.map(|i| Vec3::from(s.points[i as usize])))
        })
    }
    #[cfg(test)]
    pub(super) fn check(&self, limit: f32) {
        self.check_bounds(-2., limit);
    }
    #[cfg(test)]
    pub(super) fn check_bounds(&self, front: f32, limit: f32) {
        for s in &self.0 {
            for &[x, y, z] in &s.points {
                assert!(
                    x.abs() < 1.65 && (0.0..4.0).contains(&y) && (front..=limit).contains(&z),
                    "coachwork outside its footprint at {x}, {y}, {z} ({front}..={limit})"
                );
            }
            assert_eq!(s.normals.len(), s.points.len());
            assert!(s.uv.is_empty() || s.points.len() == s.uv.len());
            assert!(s.uv.iter().flatten().all(|v| (0.0..=1.0).contains(v)));
            assert!(s.triangles.iter().all(|&i| (i as usize) < s.points.len()));
            assert!(s.normals.iter().all(|&n| Vec3::from(n).is_normalized()));
        }
    }
}

// The cab is hollow. The window band and belt moulding are open rings,
// with a separate floor and roof. Solid caps would bisect the driver.
impl Kit {
    pub(super) fn cab_shell(&mut self, finish: Finish, sections: &[(f32, f32, f32, f32, f32)]) {
        self.form(finish, Vec3::ZERO, Quat::IDENTITY, sections, false);
    }

    pub(super) fn partition(&mut self, moving: &mut Kit, planes: &[Vec4]) {
        for (source, leaf) in self.0.iter_mut().zip(&mut moving.0) {
            // The R 420 and fire department markings belong to the door.
            // Carry the atlas coordinates with these faces, including cuts.
            let triangles = std::mem::take(&mut source.triangles);
            source.triangles.reserve(triangles.len());
            for tri in triangles.as_chunks::<3>().0 {
                let points =
                    [tri[0], tri[1], tri[2]].map(|i| Vec3::from(source.points[i as usize]));
                if planes
                    .iter()
                    .any(|&plane| points.iter().all(|p| plane.dot(p.extend(1.)) <= 0.))
                {
                    source.triangles.extend_from_slice(tri);
                    continue;
                }
                let mut inside: Vec<_> = tri
                    .iter()
                    .map(|&index| {
                        let i = index as usize;
                        (
                            Vec3::from(source.points[i]),
                            Vec3::from(source.normals[i]),
                            source.uv.get(i).copied().map(Vec2::from),
                        )
                    })
                    .collect();
                let color = source.colors[tri[0] as usize];
                for &plane in planes {
                    if inside.len() < 3 {
                        break;
                    }
                    if inside.iter().all(|p| plane.dot(p.0.extend(1.)) >= 0.) {
                        continue;
                    }
                    let mut keep = Vec::with_capacity(inside.len() + 1);
                    let mut cut = Vec::with_capacity(inside.len() + 1);
                    let mut a = *inside.last().unwrap();
                    for &b in &inside {
                        let u = plane.dot(a.0.extend(1.));
                        let v = plane.dot(b.0.extend(1.));
                        if (u < 0.) != (v < 0.) {
                            let t = u / (u - v);
                            let point = (
                                a.0.lerp(b.0, t),
                                a.1.lerp(b.1, t).try_normalize().unwrap_or(a.1),
                                a.2.zip(b.2).map(|(u, v)| u.lerp(v, t)),
                            );
                            keep.push(point);
                            cut.push(point);
                        }
                        if v < 0. {
                            keep.push(b);
                        } else {
                            cut.push(b);
                        }
                        a = b;
                    }
                    source.poly(&keep, color);
                    inside = cut;
                }
                leaf.poly(&inside, color);
            }
        }
    }
}

impl Surface {
    fn poly(&mut self, points: &[(Vec3, Vec3, Option<Vec2>)], color: [f32; 4]) {
        if points.len() < 3 {
            return;
        }
        let first = self.points.len() as u32;
        for &(p, n, uv) in points {
            self.points.push(p.to_array());
            self.normals.push(n.to_array());
            self.colors.push(color);
            if let Some(uv) = uv {
                self.uv.push(uv.to_array());
            }
        }
        for i in 2..points.len() as u32 {
            let a = points[0].0;
            let b = points[i as usize - 1].0;
            let c = points[i as usize].0;
            if (b - a).cross(c - a).length_squared() > 1e-18 {
                self.triangles.extend([first, first + i - 1, first + i]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trailer_clears_the_sleeper_and_drive_axle_through_35_degrees() {
        let cab = coachwork(Semi);
        let trailer = heavy::trailer();
        trailer.check(bounds(Semi).1);
        // The two horizontal separating planes meet at the fifth wheel.
        // The cab's frame reaches farther aft than its sleeper, while the
        // cargo body overhangs the landing gear and trailer frame.
        let sleeper = 0.60;
        for &[_, y, z] in cab.0.iter().flat_map(|s| &s.points) {
            let end = if y > SADDLE_HEIGHT + 0.0001 {
                sleeper
            } else {
                TRACTOR_END
            };
            assert!(z <= end + 0.0001, "cab at y={y}, z={z} exceeds {end}");
        }
        for &[x, y, z] in trailer.0.iter().flat_map(|s| &s.points) {
            // Minimum Z over the full yaw range, including angles where
            // the vertex is directly in front of the kingpin.
            let angle = x.abs().atan2(HITCH - z).min(35f32.to_radians());
            let closest = HITCH + (z - HITCH) * angle.cos() - x.abs() * angle.sin();
            let end = if y < SADDLE_HEIGHT - 0.0001 {
                TRACTOR_END
            } else {
                sleeper
            };
            assert!(
                closest - end > 0.05,
                "trailer at ({x},{y},{z}) sweeps to {closest}, cab ends at {end}"
            );
        }
    }

    #[test]
    fn rolling_radius_matches_ground_contact() {
        for kind in [Pickup, Bus, Tractor, Semi, Firetruck] {
            for axle in axles(kind) {
                let mesh = wheels::wheel(kind, axle);
                let mut radius: f32 = 0.;
                for slot in &mesh.0 {
                    for &[x, y, z] in &slot.points {
                        assert!(x.is_finite() && y.is_finite() && z.is_finite());
                        radius = radius.max(y.hypot(z));
                    }
                    assert!(slot.normals.iter().all(|&n| Vec3::from(n).is_normalized()));
                }
                // The raised chevron lugs on the farm tyres compress slightly.
                let tolerance = if kind == Tractor { 0.042 } else { 0.001 };
                assert!(
                    (radius - axle.radius).abs() < tolerance,
                    "{kind:?} tyre {radius}, pivot {}",
                    axle.radius
                );
            }
        }
    }
}
