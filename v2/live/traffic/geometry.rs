//! Offline capsule tests against the actual panels, tyres and mirrors. The
//! production solver runs on simple shapes. Proving its clearances deserves
//! an independent, finer-grained reference. Units are vehicle-local metres.
use super::{VehicleType, access};
use bevy::prelude::*;

type Face = [Vec3; 3];
pub(in crate::live) struct Panels {
    lo: Vec3,
    hi: Vec3,
    content: Content,
}

enum Content {
    Triangles(Box<[Face]>),
    Branch(Box<[Panels; 2]>),
}

impl Panels {
    pub(in crate::live) fn new(kind: VehicleType, variant: Option<u32>) -> Self {
        let mut faces = access::panels(kind, variant);
        assert!(!faces.is_empty());
        Self::split(&mut faces)
    }
    fn split(faces: &mut [Face]) -> Self {
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = Vec3::splat(f32::MIN);
        for &p in faces.iter().flatten() {
            lo = lo.min(p);
            hi = hi.max(p);
        }
        let content = if faces.len() <= 12 {
            Content::Triangles(faces.into())
        } else {
            let span = hi - lo;
            let axis = if span.x >= span.y.max(span.z) {
                0
            } else if span.y >= span.z {
                1
            } else {
                2
            };
            let mid = faces.len() / 2;
            let mean = |f: &Face| f[0][axis] + f[1][axis] + f[2][axis];
            faces.select_nth_unstable_by(mid, |a, b| mean(a).total_cmp(&mean(b)));
            let (left, right) = faces.split_at_mut(mid);
            Content::Branch(Box::new([Self::split(left), Self::split(right)]))
        };
        Self { lo, hi, content }
    }

    pub(in crate::live) fn hits(&self, from: Vec3, to: Vec3, radius: f32) -> bool {
        let r = Vec3::splat(radius);
        let a = from.min(to) - r;
        let b = from.max(to) + r;
        self.check(from, to, radius, a, b)
    }

    fn check(&self, from: Vec3, to: Vec3, r: f32, lo: Vec3, hi: Vec3) -> bool {
        if lo.cmpgt(self.hi).any() || hi.cmplt(self.lo).any() {
            return false;
        }
        let d = to - from;
        // Clip long sight lines against the enlarged branch bounds.
        if d.length_squared() > 0.14 {
            let (mut near, mut far) = (0.0_f32, 1.0_f32);
            for k in 0..3 {
                if d[k].abs() < 1e-7 {
                    continue;
                }
                let x = (self.lo[k] - r - from[k]) / d[k];
                let y = (self.hi[k] + r - from[k]) / d[k];
                near = near.max(x.min(y));
                far = far.min(x.max(y));
                if near > far {
                    return false;
                }
            }
        }
        match &self.content {
            Content::Triangles(faces) => faces.iter().any(|&face| capsule(from, to, r, face)),
            Content::Branch(nodes) => nodes.iter().any(|n| n.check(from, to, r, lo, hi)),
        }
    }
}

// Distance between finite segments, including parallel edges and point caps.
fn edge(a: Vec3, b: Vec3, p: Vec3, q: Vec3) -> f32 {
    let (u, v, w) = (b - a, q - p, a - p);
    let (aa, bb, cc) = (u.length_squared(), u.dot(v), v.length_squared());
    let (d, e) = (u.dot(w), v.dot(w));
    let det = aa * cc - bb * bb;
    let mut s = if det > 1e-16 {
        ((bb * e - cc * d) / det).clamp(0., 1.)
    } else {
        0.
    };
    let t = (bb * s + e) / cc.max(1e-16);
    if !(0.0..=1.).contains(&t) || cc < 1e-16 {
        s = ((bb * t.clamp(0., 1.) - d) / aa.max(1e-16)).clamp(0., 1.);
    }
    (w + u * s - v * t.clamp(0., 1.)).length_squared()
}

fn capsule(from: Vec3, to: Vec3, r: f32, [a, b, c]: Face) -> bool {
    let normal = (b - a).cross(c - a);
    let n2 = normal.length_squared();
    let (start, end) = ((from - a).dot(normal), (to - a).dot(normal));
    let rr = r * r;
    if start * end > 0. && start.abs().min(end.abs()).powi(2) > rr * n2 {
        return false;
    }
    let edges = [(a, b), (b, c), (c, a)];
    if n2 > 1e-19 {
        // If the closest point projects into the face, the perpendicular
        // distance is conclusive. All remaining extrema are on the edges.
        let p = if start * end <= 0. && start != end {
            from.lerp(to, start / (start - end))
        } else if start.abs() <= end.abs() {
            from
        } else {
            to
        };
        if edges
            .iter()
            .all(|&(u, v)| (v - u).cross(p - u).dot(normal) >= 0.)
        {
            return true;
        }
    }
    edges.iter().any(|&(u, v)| edge(from, to, u, v) <= rr)
}

#[test]
fn capsule_hits_through_a_face_at_the_rim_and_when_parallel() {
    let face = [Vec3::ZERO, Vec3::X, Vec3::Y];
    let mid = vec3(0.3, 0.3, 0.);
    assert!(capsule(mid - Vec3::Z, mid + Vec3::Z, 0., face));
    let a = vec3(-1., 0.2, 0.02);
    let b = a + 2. * Vec3::X;
    assert!(capsule(a, b, 0.021, face));
    assert!(!capsule(a, b, 0.019, face));
    assert!(capsule(Vec3::X, 2. * Vec3::X, 0., face));
    assert!(!capsule(Vec3::ONE, Vec3::ZERO + Vec3::Y * 2., 0.05, face));
}
