//! One set of pick and selection bounds in each cabinet's local frame.
//! A long fleet slot can extend beyond its grid cell in the driving aisle.
use super::*;
use crate::live::{
    bay,
    scenery::Batch,
    terrain::{CanopyDeck, stall_extent},
};
use bevy::ecs::system::SystemParam;
use kilowatt_tycoon::ui::{DockedInspector, RadialMenu};

#[derive(Clone, Copy, PartialEq)]
pub(in crate::live) struct Footprint {
    pub(in crate::live) head: f32,
    side: bool,
    floating: bool,
    pub(in crate::live) mouth: f32,
}

impl Footprint {
    pub(in crate::live) fn new(site: &SiteState, pad: (i32, i32)) -> Option<Self> {
        let (i, j) = site
            .grid
            .get_tile(pad.0, pad.1)?
            .linked_parking_bay
            .or_else(|| site.grid.charger_bay_for_pad(pad.0, pad.1))?;
        let (head, mouth) = stall_extent(&site.grid, i, j, site.archetype);
        use kilowatt_tycoon::resources::TileContent;
        let content = site.grid.get_content(i, j);
        Some(Self {
            head,
            mouth,
            side: content == TileContent::CamperBay,
            floating: content == TileContent::BoatSlip,
        })
    }

    pub(in crate::live) fn placement_center(self) -> Vec3 {
        let shift = 0.5 * (self.mouth - self.head);
        let height = if self.floating { -0.459 } else { 0.016 };
        if self.side {
            vec3(-shift, height, bay::PITCH)
        } else {
            vec3(0., height, bay::PITCH + shift)
        }
    }

    fn contains(self, p: Vec2) -> bool {
        let (across, along) = if self.side {
            (p.y - bay::PITCH, -p.x)
        } else {
            (p.x, p.y - bay::PITCH)
        };
        p.abs().cmple(bay::SLAB).all()
            || (across.abs() <= bay::HALF_WIDTH && (-self.head..=self.mouth).contains(&along))
    }

    pub(in crate::live) fn mesh(self, tint: u32) -> Mesh {
        // Bright short corners are legible from overhead without covering
        // the bay number, plugged-in cable, wheel stop or driver.
        let mut marks = Batch::default();
        let mut bracket = |x: f32, y: f32, z: f32, toward: f32, arm: f32, w: f32| {
            let mut stripe = |cx: f32, cz: f32, dx: f32, dz: f32| {
                let (cx, cy, cz, dx, dz) = if self.side && z > 1. {
                    (bay::PITCH - cz, y, bay::PITCH + cx, dz, dx)
                } else {
                    (
                        cx,
                        if self.floating && z > 1. { -0.45 } else { y },
                        cz,
                        dx,
                        dz,
                    )
                };
                marks.add(
                    Mesh::from(Rectangle::new(dx, dz)),
                    vec3(cx, cy, cz),
                    Vec3::ONE,
                    Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
                    tint,
                );
            };
            stripe(x - x.signum() * (arm - w) * 0.5, z, arm, w);
            stripe(x, z + toward * arm * 0.5, w, arm - w);
        };
        for side in [-1., 1.] {
            let x = side * bay::HALF_WIDTH;
            bracket(x, 0.022, bay::PITCH - self.head, 1., 0.82, 0.155);
            bracket(x, 0.022, bay::PITCH + self.mouth, -1., 0.82, 0.155);
            for end in [-1., 1.] {
                bracket(
                    side * (bay::SLAB.x - 0.06),
                    bay::DECK + 0.014,
                    end * (bay::SLAB.y - 0.075),
                    -end,
                    0.56,
                    0.108,
                );
            }
        }
        marks.0.unwrap()
    }
}

#[derive(SystemParam)]
pub(in crate::live) struct BayPicker<'w, 's> {
    scene: Res<'w, Scene>,
    sites: Res<'w, MultiSiteManager>,
    chargers: Query<'w, 's, (Entity, &'static Charger, &'static BelongsToSite)>,
    inspector: Query<'w, 's, &'static RadialMenu, With<DockedInspector>>,
    roofs: Query<'w, 's, (&'static CanopyDeck, &'static InheritedVisibility)>,
}

impl BayPicker<'_, '_> {
    /// A roof cut away by the current camera must also stop taking taps.
    pub(in crate::live) fn covered(&self, ray: Ray3d) -> Option<Entity> {
        let site = self.sites.active_site()?;
        let pad = self
            .roofs
            .iter()
            .filter(|(_, visible)| visible.get())
            .find_map(|(roof, _)| roof.hit(ray))?;
        self.chargers.iter().find_map(|(id, c, owner)| {
            (owner.site_id == site.id && c.grid_position == Some(pad)).then_some(id)
        })
    }

    pub(in crate::live) fn toggle(&self, id: Entity) -> Option<Entity> {
        (!self.inspector.iter().any(|v| v.charger_entity == id)).then_some(id)
    }

    /// Called only if the pointer missed the fault badge, cabinet, people
    /// and vehicles. A second click on the same slot closes its inspector.
    pub(in crate::live) fn pick(&self, ray: Ray3d) -> Option<Entity> {
        let site = self.sites.active_site()?;
        let t = ray.intersect_plane(Vec3::ZERO, InfinitePlane3d::new(Vec3::Y))?;
        let point = ray.get_point(t);
        self.chargers
            .iter()
            .find_map(|(id, c, owner)| {
                if owner.site_id != site.id {
                    return None;
                }
                let pad = c.grid_position?;
                let frame = mounting(&self.scene, site, pad);
                let local = frame.rotation.inverse() * (point - frame.translation);
                Footprint::new(site, pad)?
                    .contains(local.xz())
                    .then_some(id)
            })
            .and_then(|id| self.toggle(id))
    }
}

#[derive(Default)]
pub(super) struct Highlight {
    marker: Option<(Entity, Footprint)>,
    pose: Option<Transform>,
}

impl Highlight {
    pub(super) fn update(
        &mut self,
        selected: Option<(&SiteState, (i32, i32))>,
        scene: &Scene,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
    ) {
        let target = selected.and_then(|(site, pad)| {
            let shape = Footprint::new(site, pad)?;
            let mut pose = mounting(scene, site, pad);
            pose.translation.y = 0.;
            Some((pose, shape))
        });
        let Some((pose, shape)) = target else {
            if self.pose.take().is_some()
                && let Some((id, _)) = self.marker
            {
                commands.entity(id).insert(Visibility::Hidden);
            }
            return;
        };
        if let Some((id, prior)) = &mut self.marker {
            if self.pose != Some(pose) {
                commands.entity(*id).insert((pose, Visibility::Inherited));
            }
            if *prior != shape {
                commands
                    .entity(*id)
                    .insert(Mesh3d(meshes.add(shape.mesh(0xffc326))));
                *prior = shape;
            }
        } else {
            let id = commands
                .spawn((
                    Name::new("Selected charger and parking space"),
                    Mesh3d(meshes.add(shape.mesh(0xffc326))),
                    MeshMaterial3d(materials.add(StandardMaterial {
                        unlit: true,
                        ..default()
                    })),
                    pose,
                    NotShadowCaster,
                ))
                .id();
            self.marker = Some((id, shape));
        }
        self.pose = Some(pose);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn painted_corners_match_the_pick_area_and_miss_the_aisle() {
        for mouth in [1.91, 2.67, 5.89, 7.84] {
            let shape = Footprint {
                head: 2.84,
                mouth,
                side: false,
                floating: false,
            };
            assert!(shape.contains(Vec2::ZERO));
            assert!(shape.contains(vec2(1.68, bay::PITCH + mouth - 0.01)));
            assert!(!shape.contains(vec2(0., bay::PITCH + mouth + 0.01)));
            assert!(!shape.contains(vec2(1.86, bay::PITCH)));
            assert!(!shape.contains(vec2(0., 1.)));
            let mesh = shape.mesh(0xffc326);
            let points = mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap();
            assert_eq!(points.len(), 64);
            for &[x, _, z] in points {
                assert!(x.abs() < 2.);
                assert!(z < bay::PITCH + mouth + 0.08);
            }
        }
    }
}
