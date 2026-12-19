//! Mating-face reference. The cable turns around its vertical axis, while
//! the vehicle stays facing the viewer. Project every callout from the same
//! three-dimensional socket or pin that the camera is actually showing.
use super::{
    Family, View, Workshop, charger,
    panel::{self, Field, Timeline},
    studio::FOV,
};
use crate::live::inspect::{DIM, GOLD, INK, MINT, PAPER};
use bevy::prelude::*;
use std::f32::consts::PI;

const SIZE: Vec2 = vec2(panel::WIDTH as f32, panel::HEIGHT as f32);
const DISTANCE: f32 = 0.644;

pub(super) fn eye(inlet: Family) -> Transform {
    Transform::from_xyz(
        0.,
        if inlet.positions() == 5 { 0. } else { -0.024 },
        DISTANCE,
    )
}

pub(super) fn face(end: View) -> Transform {
    let offset = DISTANCE * (FOV / 2.).tan() * 0.5 * SIZE.x / SIZE.y;
    if end == View::Plug {
        Transform::from_xyz(-offset, 0., 0.).with_rotation(Quat::from_rotation_y(PI))
    } else {
        Transform::from_xyz(offset, 0., 0.)
    }
}

fn pin(inlet: Family, end: View, i: usize) -> Vec2 {
    let (x, y, _) = if inlet == Family::Mcs {
        charger::MCS_PINS[i]
    } else if inlet == Family::Nacs {
        charger::NACS_PINS[i]
    } else {
        charger::PINS[i]
    };
    let end_z = if end == View::Plug {
        0.
    } else {
        charger::pin_tip_z(i)
    };
    let local = face(end).transform_point(vec3(x, y, end_z)) - eye(inlet).translation;
    let k = SIZE.y / (-local.z * 2. * (0.5 * FOV).tan());
    SIZE * 0.5 + local.truncate() * vec2(k, -k)
}

fn tag(inlet: Family, end: View, i: usize) -> Vec2 {
    let x = center_x(end);
    let side = (pin(inlet, end, i).x - x).signum();
    let ac = inlet.positions() == 5;
    let (dx, y) = if inlet == Family::Mcs {
        match i {
            5 | 6 => (93., 91.),
            0 | 1 => (113., 206.),
            3 | 4 => (113., 307.),
            _ => (0., 380.),
        }
    } else {
        match i {
            0 | 1 => (72., if ac { 113. } else { 87. }),
            2 => (0., if ac { 358. } else { 264. }),
            3 | 4 => (118., if ac { 268. } else { 218. }),
            _ => (73., 391.),
        }
    };
    vec2(x + side * dx, y)
}

fn center_x(end: View) -> f32 {
    SIZE.x * if end == View::Plug { 0.25 } else { 0.75 }
}

pub(super) fn pick(w: &Workshop, cursor: Vec2) -> Option<usize> {
    let at = (cursor + 0.5) * SIZE;
    let end = if cursor.x < 0. {
        View::Plug
    } else {
        View::Inlet
    };
    (0..w.pin_count(end))
        .filter_map(|i| {
            let distance = pin(w.inlet, end, i).distance(at);
            let offset = (tag(w.inlet, end, i) - at).abs();
            (distance < 12. + charger::PINS[i].2 * 1450. || (offset.x < 34. && offset.y < 15.))
                .then_some((distance, i))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, i)| i)
}

fn place(point: Vec2, size: Vec2) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(point.x - size.x / 2.),
        top: px(point.y - size.y / 2.),
        width: px(size.x),
        height: px(size.y),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..default()
    }
}

pub(super) fn mount(
    parent: &mut ChildSpawnerCommands,
    font: &Handle<Font>,
    cable: Family,
    inlet: Family,
) {
    parent
        .spawn((
            Timeline::Map(inlet),
            place(SIZE / 2., SIZE),
            Pickable::IGNORE,
        ))
        .with_children(|map| {
            map.spawn((
                place(SIZE / 2., vec2(1., SIZE.y - 38.)),
                BackgroundColor(DIM.with_alpha(0.3)),
                Pickable::IGNORE,
            ));
            for (end, heading, accent) in [
                (View::Plug, "Cable   /   Female sockets", MINT),
                (View::Inlet, "Vehicle   /   Male pins", PAPER),
            ] {
                map.spawn((
                    Node {
                        border_radius: BorderRadius::all(px(6.)),
                        ..place(vec2(center_x(end), 33.), vec2(241., 33.))
                    },
                    BackgroundColor(INK.with_alpha(0.94)),
                    Pickable::IGNORE,
                ))
                .with_child(panel::text(font, heading, 16., accent));
                let family = if end == View::Plug { cable } else { inlet };
                for i in 0..family.positions() {
                    let p = pin(inlet, end, i);
                    let t = tag(inlet, end, i);
                    let dir = (t - p).normalize();
                    let a = p + dir * (charger::PINS[i].2 * 2350. + 5.);
                    let len = a.distance(t);
                    map.spawn((
                        place((a + t) / 2., vec2(len, 1.5)),
                        UiTransform::from_rotation(Rot2::radians(dir.to_angle())),
                        BackgroundColor(accent.with_alpha(0.78)),
                        Pickable::IGNORE,
                    ));
                    map.spawn((
                        Node {
                            border_radius: BorderRadius::all(px(2.)),
                            ..place(a, Vec2::splat(4.))
                        },
                        BackgroundColor(accent),
                        Pickable::IGNORE,
                    ));
                    let empty = cable == Family::Ccs1 && end == View::Plug && i < 2;
                    map.spawn((
                        Node {
                            border_radius: BorderRadius::all(px(6.)),
                            ..place(t, vec2(66., 27.))
                        },
                        BackgroundColor(INK.with_alpha(0.94)),
                        Pickable::IGNORE,
                    ))
                    .with_child((Field::Callout(i, empty), panel::text(font, "", 15., GOLD)));
                }
            }
            let note = match (cable, inlet) {
                (Family::Ccs1, _) => "CCS1     ·     Two AC wells have no terminals",
                (Family::J1772, Family::J1772) => "J1772     ·     5 matching contacts",
                (Family::Mcs, _) => "MCS     ·     7 matching contacts",
                (Family::Nacs, _) => "NACS     ·     Shared AC and DC pins",
                (Family::J1772, _) => "J1772 on CCS1     ·     Both DC pins stay clear",
            };
            map.spawn((
                Node {
                    border_radius: BorderRadius::all(px(6.)),
                    ..place(vec2(SIZE.x / 2., SIZE.y - 26.), vec2(320., 30.))
                },
                BackgroundColor(INK.with_alpha(0.92)),
                Pickable::IGNORE,
            ))
            .with_child(panel::text(font, note, 14., DIM));
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use kilowatt_tycoon::resources::GameSpeed;

    #[test]
    fn ac_on_a_combo_inlet_has_no_phantom_dc_sockets() {
        let mut w = Workshop::new(Entity::PLACEHOLDER, 0, 1, GameSpeed::Normal, default());
        w.select_inlet(Family::Ccs1);
        assert_eq!(w.view, View::Pinout);
        for i in 0..7 {
            for end in [View::Plug, View::Inlet] {
                let valid = i < 5 || end == View::Inlet;
                for p in [pin(w.inlet, end, i), tag(w.inlet, end, i)] {
                    assert_eq!(pick(&w, p / SIZE - 0.5), valid.then_some(i));
                }
            }
        }
        for index in [5, 6] {
            w.select_pin(index);
            assert_eq!(w.pin, Some(index));
            w.reset_view(View::Inlet, w.pin);
            assert_eq!(w.pin, Some(index));
            w.reset_view(View::Plug, w.pin);
            assert_eq!(w.pin, None);
            w.reset_view(View::Pinout, None);
            w.select_pin(index);
            w.select_inlet(Family::J1772);
            assert_eq!(w.pin, None);
            w.select_inlet(Family::Ccs1);
        }
        let mut dc = Workshop::new(Entity::PLACEHOLDER, 0, 3, GameSpeed::Normal, default());
        dc.select_inlet(Family::J1772);
        assert_eq!(dc.inlet, Family::Ccs1);
    }

    #[test]
    fn nacs_ac_and_dc_share_five_pickable_contacts_and_reverse_the_plug() {
        for model in [1, 3] {
            let mut w = Workshop::new(Entity::PLACEHOLDER, 0, model, GameSpeed::Normal, default());
            w.installed = Some(kilowatt_tycoon::components::LeadSet::single(Family::Nacs));
            w.inlet = Family::Nacs;
            w.reset_view(View::Pinout, None);
            let labels = w.cable().labels(model != 1);
            assert_eq!(
                &labels[..2],
                if model == 1 {
                    &["L1", "L2/N"]
                } else {
                    &["DC+", "DC−"]
                }
            );
            assert_eq!(charger::used_pins(w.plug_model()), 0..5);
            for end in [View::Plug, View::Inlet] {
                for i in 0..5 {
                    for point in [pin(w.inlet, end, i), tag(w.inlet, end, i)] {
                        assert_eq!(pick(&w, point / SIZE - 0.5), Some(i));
                    }
                }
                assert_eq!(
                    pin(w.inlet, end, 0).x < pin(w.inlet, end, 1).x,
                    end == View::Inlet
                );
            }
            w.reset_view(View::Section, None);
            assert_eq!(w.pin, Some(1));
        }
    }

    #[test]
    fn contact_order_matches_both_manufacturer_mating_faces_latch_up() {
        // These are the front views in Phoenix Contact drawings 1162163
        // (inlet), 1488548 (AC cable) and 1432352 (DC cable).
        for (model, end, order) in [
            (
                charger::MCS,
                View::Inlet,
                ["DC−", "DC+", "PHY1", "PHY2", "ID", "CE", "PE"],
            ),
            (
                charger::MCS,
                View::Plug,
                ["DC+", "DC−", "PHY2", "PHY1", "CE", "ID", "PE"],
            ),
            (1, View::Inlet, ["L2/N", "L1", "CP", "CS", "PE", "", ""]),
            (1, View::Plug, ["L1", "L2/N", "CS", "CP", "PE", "", ""]),
            (
                3,
                View::Inlet,
                ["L2/N", "L1", "CP", "CS", "PE", "DC−", "DC+"],
            ),
            (
                3,
                View::Plug,
                ["empty", "empty", "CS", "CP", "PE", "DC+", "DC−"],
            ),
        ] {
            let mut w = Workshop::new(Entity::PLACEHOLDER, 0, model, GameSpeed::Normal, default());
            w.reset_view(View::Pinout, None);
            let mut samples = vec![];
            for (i, &contact) in w
                .cable()
                .labels(model != 1)
                .iter()
                .take(w.pin_count(end))
                .enumerate()
            {
                let p = pin(w.inlet, end, i);
                let q = tag(w.inlet, end, i);
                for center in [p, q] {
                    assert_eq!(pick(&w, center / SIZE - 0.5), Some(i));
                }
                let label = if end == View::Plug && !charger::used_pins(model).contains(&i) {
                    "empty"
                } else {
                    contact
                };
                samples.push((p, label));
            }
            samples.sort_by_key(|(p, _)| (p.y.round() as u32, p.x.round() as u32));
            let names = samples.iter().map(|p| p.1).collect::<Vec<_>>();
            assert_eq!(&names, &order[..w.pin_count(end)]);
        }
    }
}
