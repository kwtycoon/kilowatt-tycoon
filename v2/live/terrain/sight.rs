//! Cut away scenery only when it crosses the line to the inspection focus.
//! Aiming directly at a structure keeps it in view. Photo mode preserves
//! the same sightline when the interface disappears.
use super::*;

#[derive(Component)]
pub(crate) struct Obstacle {
    center: Vec3,
    half: Vec3,
    clearance: f32,
}

/// Large props must have independent visibility even when composed of
/// multiple materials. They are still baked only on grid revision.
pub(super) fn separate(blocks: &mut Vec<Block>) -> &mut Block {
    blocks.push(Block::default());
    blocks.last_mut().unwrap()
}

impl Obstacle {
    pub(super) fn from_block(block: &Block) -> Self {
        // Measure the above-ground geometry. A concrete apron extending
        // in front of a transformer should not hide the equipment.
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        for batch in [
            &block.walls,
            &block.timber,
            &block.brick,
            &block.stone,
            &block.fixtures,
            &block.windows,
            &block.glass,
            &block.lights,
        ] {
            if let Some(mesh) = &batch.0 {
                for &p in mesh
                    .attribute(Mesh::ATTRIBUTE_POSITION)
                    .unwrap()
                    .as_float3()
                    .unwrap()
                {
                    if p[1] > 0.34 {
                        let position = Vec3::from_array(p);
                        lo = lo.min(position);
                        hi = hi.max(position);
                    }
                }
            }
        }
        debug_assert!(lo.is_finite() && hi.is_finite());
        lo.y = 0.;
        Self {
            center: (lo + hi) * 0.5,
            half: (hi - lo) * 0.5,
            clearance: 0.,
        }
    }

    pub(in crate::live) fn new(center: Vec3, width: f32, height: f32, depth: f32) -> Self {
        Self {
            center,
            half: vec3(width, height, depth) * 0.5,
            clearance: 0.,
        }
    }

    pub(super) fn post(center: Vec3, width: f32, height: f32, depth: f32) -> Self {
        // A bulb just beside the center ray can fill half the frame and
        // trigger bloom. Also keep a small clear zone around the lens.
        Self {
            clearance: 1.6,
            ..Self::new(center, width, height, depth)
        }
    }

    pub(super) fn canopy_post(base: Vec3) -> Self {
        // Clear the width of a work area around the focal point. A post
        // can cover a fuse or the cable being handled just off centre.
        let width = 2. * (crate::live::bay::PV_FOOT + 0.42);
        Self {
            clearance: 0.3,
            ..Self::new(base + Vec3::Y * 1.94, width, 3.88, width)
        }
    }

    // Clip a finite segment, not a half-line. A building behind the selected
    // car or behind the lens must never vanish.
    pub(crate) fn obscures(&self, eye: Vec3, target: Vec3) -> bool {
        let start = eye - self.center;
        if start.abs().cmplt(self.half + self.clearance).all() {
            return true;
        }
        // An elevated deck can hide a driver directly underneath it.
        // Keep the deck in wide views and whenever it is itself the
        // inspection target. Grounded buildings still behave as a whole.
        let under_roof = target.y < self.center.y - self.half.y - 0.1
            && eye.distance_squared(target) < 32. * 32.;
        if !under_roof
            && (target - self.center)
                .abs()
                .xz()
                .cmple(self.half.xz())
                .all()
        {
            return false;
        }
        let delta = target - eye;
        let (mut near, mut far) = (0_f32, 1_f32);
        for axis in 0..3 {
            if delta[axis].abs() < 0.0001 {
                if start[axis].abs() > self.half[axis] {
                    return false;
                }
                continue;
            }
            let a = (-self.half[axis] - start[axis]) / delta[axis];
            let b = (self.half[axis] - start[axis]) / delta[axis];
            near = near.max(a.min(b));
            far = far.min(a.max(b));
            if near > far {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_side_view_of_a_repair_hides_only_the_nearer_canopy_post() {
        let post = crate::live::bay::PV_POST;
        let target = vec3(0., 1.1, 0.35);
        for side in [-1., 1.] {
            let column = Obstacle::canopy_post(vec3(post.x * side, 0., post.y));
            assert!(column.obscures(vec3(3.6 * side, 1.7, 0.4), target));
            assert!(!column.obscures(vec3(-3.6 * side, 1.7, 0.4), target));
            assert!(!column.obscures(vec3(0., 1.9, 4.), target));
            assert!(!column.obscures(vec3(0., 1.9, -4.), target));
        }
    }
    #[test]
    fn an_overhead_deck_cuts_away_only_for_close_obstructed_views() {
        let roof = Obstacle::new(vec3(0., 4.4, 0.), 20., 1.2, 7.2);
        let port = vec3(0., 1., 0.);
        assert!(roof.obscures(vec3(3., 10., 4.), port));
        assert!(!roof.obscures(vec3(3., 3.5, 6.), port));
        assert!(!roof.obscures(vec3(3., 47., 4.), port));
        assert!(!roof.obscures(vec3(3., 10., 4.), roof.center));
    }
    #[test]
    fn close_lamp_misses_the_center_ray_but_fills_the_lens() {
        let base = vec3(0., 2.65, 0.);
        let lamp = Obstacle::post(base, 0.64, 5.3, 0.64);
        let target = vec3(0., 0.85, -12.);
        assert!(lamp.obscures(vec3(0.59, 4.53, 0.65), target));
        assert!(!lamp.obscures(vec3(3.6, 4.53, 2.), target));
        assert!(!lamp.obscures(vec3(0., 8., 2.), target));
    }
    #[test]
    fn quick_charge_enclosure_obscures_the_neighboring_bay_at_eye_level() {
        let mut block = Block::default();
        locations::bin(&mut block, 0., 0.);
        let bins = Obstacle::from_block(&block);
        let customer = vec3(4.38, 0.98, 0.);
        assert!(bins.obscures(vec3(-2., 1.95, 0.35), customer));
        assert!(!bins.obscures(vec3(8., 3., 5.), customer));
        assert!(!bins.obscures(vec3(4.8, 12., 3.), customer));
    }
    #[test]
    fn cutaway_only_in_front_of_the_target() {
        let store = Obstacle::new(vec3(0., 2.5, 0.), 12., 5., 10.);
        let eye = vec3(0., 4., 15.);
        assert!(store.obscures(eye, vec3(0., 1., -10.)));
        assert!(!store.obscures(eye, vec3(0., 1., 9.)));
        assert!(!store.obscures(eye, Vec3::ZERO));
        assert!(!store.obscures(eye, vec3(0., 0., 33.)));
        assert!(!store.obscures(vec3(0., 25., 15.), vec3(0., 1., -10.)));
        assert!(store.obscures(vec3(0., 2., 0.), vec3(0., 1., -10.)));
        let trim = Obstacle::new(vec3(0., 5., 0.), 26., 1., 9.);
        assert!(!trim.obscures(eye, vec3(0., 1., -10.)));
    }
}
