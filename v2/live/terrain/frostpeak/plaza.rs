//! The timber bents live between bays. Their foundations occupy authored
//! CanopyColumn cells. Roofs cut away independently for building and service.
use super::*;

#[derive(Component)]
pub(in crate::live) struct Roof;

const PITCH: f32 = 0.139;
const HEIGHT: f32 = 4.51;
const SLED_POST: f32 = 1.36;
const SLED_LEGS: f32 = 1.21;

/// The plough leaves short piles with footpaths between them. Each is
/// shared by the rendered snow and the walk mesh. Rebuild the small drifts
/// with the lot so installing a transformer clears the snow beneath it.
pub(in crate::live) struct Snowbank {
    a: Vec3,
    b: Vec3,
    radius: f32,
    height: f32,
    pole: Option<f32>,
}

impl Snowbank {
    pub(in crate::live) fn footprint(&self) -> (Vec2, Vec2) {
        // Both tips taper down to the ground over the last half metre.
        let span = (self.b - self.a).xz().abs();
        let side = span.normalize().perp().abs();
        let half = span * 0.5 - span.normalize() * 0.32 + side * self.radius;
        ((self.a + self.b).xz() * 0.5, half)
    }
}

pub(in crate::live) fn snowbanks(
    grid: &SiteGrid,
    center: impl Fn(i32, i32) -> Vec3,
    mut emit: impl FnMut(Snowbank),
) {
    let mut rng = StdRng::seed_from_u64(3928);
    let equipment: Vec<_> = grid
        .iter_tiles()
        .filter(|(_, t)| t.content.is_anchor() || t.content.is_occupied())
        .map(|((x, y), _)| center(x, y).xz())
        .collect();
    let mut place = |a: Vec3, b: Vec3, radius, height, pole| {
        let bank = Snowbank {
            a,
            b,
            radius,
            height,
            pole,
        };
        let (mid, half) = bank.footprint();
        // The whole heap goes away if any part would intersect a build.
        let extent = half + Vec2::splat(2.0);
        if !equipment
            .iter()
            .any(|p| (*p - mid).abs().cmplt(extent).all())
        {
            emit(bank);
        }
    };
    for i in -9..=9 {
        let x = i as f32 * 8.;
        // Leave the painted crossing at X = 2 m open across the road.
        let end = if i == 0 { 0.51 } else { 3.12 };
        place(
            vec3(x - 3.12, 0., 28.87),
            vec3(x + end, 0., 28.87),
            0.885,
            rng.random_range(0.73..1.14),
            (i % 2 == 0).then_some(x),
        );
    }
    for i in 0..grid.width {
        for j in 0..grid.height {
            let p = center(i, j);
            match grid.get_content(i, j) {
                CanopyColumn => place(
                    p - Vec3::Z * 1.32,
                    p + Vec3::Z * 2.55,
                    1.29,
                    rng.random_range(0.46..0.84),
                    None,
                ),
                SledBay => place(
                    p + vec3(-6.44, 0., -2.3),
                    p + vec3(-6.44, 0., 2.4),
                    0.7,
                    0.66,
                    None,
                ),
                _ => {}
            }
        }
    }
    for x in [-42., -26., -9., 6., 24.] {
        place(
            vec3(x, 0., 3.21),
            vec3(x + 5.72, 0., 3.21),
            0.686,
            0.44,
            None,
        );
    }
}

pub(in crate::live::terrain) fn plough(
    grid: &SiteGrid,
    center: impl Fn(i32, i32) -> Vec3,
    b: &mut Block,
    parent: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    server: &AssetServer,
) {
    let mut snow = Surface::default();
    snowbanks(grid, center, |heap| {
        bank(&mut snow, heap.a, heap.b, heap.radius, heap.height);
        if let Some(x) = heap.pole {
            b.fixtures.post(x, heap.a.z, 0., 1.87, 0.049, CORAL);
            b.paint.post(x, heap.a.z, 1.52, 1.74, 0.052, IVORY);
        }
    });
    parent.spawn((
        Mesh3d(meshes.add(snow.blended(4.6, 0.85))),
        MeshMaterial3d(materials.add(snowpack(server))),
    ));
}

/// The district mesh, snow shadow and weather share one exact footprint.
/// Positions are in scene space, including the active station offset.
pub(in crate::live) struct Shelter {
    mid: Vec3,
    size: Vec2,
    sled: bool,
}

impl Shelter {
    pub(in crate::live) fn covers(&self, p: Vec3) -> bool {
        let delta = p - self.mid;
        delta.xz().abs().cmple(self.size * 0.5).all() && delta.y < HEIGHT - delta.z * PITCH
    }
}

pub(in crate::live) fn shelters(center: impl Fn(i32, i32) -> Vec3) -> [Shelter; 6] {
    std::array::from_fn(|index| {
        if index < 2 {
            Shelter {
                mid: center([7, 15][index], 7) + Vec3::Z * 2.26,
                size: vec2(25.42, 8.73),
                sled: false,
            }
        } else {
            let pad = 5 + (index as i32 - 2) * 4;
            Shelter {
                mid: center(pad, 12) + Vec3::X * 0.89,
                size: vec2(7.17, 5.06),
                sled: true,
            }
        }
    })
}

// Short snow sheds take the two approaches into the mountainside.
// The rising terrain overlaps the roof behind the last timber bent.
fn gallery(b: &mut Block, side: f32) {
    let x = |distance| side * distance;
    b.walls
        .block([x(96.), 2.59, 24.], [0.3, 5.26, 8.6], 0x080d15);
    b.stone
        .block([x(98.), 5.61, 24.], [20., 0.84, 12.], 0x838782);
    b.walls.block([x(98.), 6.18, 24.], [20.3, 0.4, 12.3], SNOW);
    for edge in [-1., 1.] {
        let z = 24. + edge * 5.05;
        b.stone
            .block([x(98.), 2.55, z], [20., 5.28, 1.56], 0x717479);
        for u in [88., 91.6, 95.2] {
            b.timber.block([x(u), 2.56, z], [0.82, 5.24, 1.91], BARK);
            b.timber
                .block([x(u), 4.99, 24. + edge * 2.5], [0.86, 0.44, 5.], TIMBER);
            b.lights.block(
                [x(u), 4.68, 24. + edge * 3.76],
                [0.74, 0.16, 0.21],
                0xffce79,
            );
        }
        for i in 0..4 {
            b.paint.block(
                [x(87.56), 0.47 + i as f32 * 0.48, z],
                [0.08, 0.24, 1.35],
                0xffb326,
            );
        }
    }
}

pub(super) fn build(
    set: &mut Resort,
    b: &mut Block,
    snow: &mut Surface,
    grid: &SiteGrid,
    center: impl Fn(i32, i32) -> Vec3,
) {
    let mut asphalt = Block::default();
    asphalt
        .paving
        .block([0., -0.13, 16.], [88., 0.26, 24.], 0xe2e2ea);
    for s in [-1., 1.] {
        gallery(b, s);
        asphalt
            .paving
            .block([s * 70., -0.13, 24.], [52., 0.26, 8.], 0xd3d1d1);
        for i in 0..13 {
            b.paint.block(
                [s * (46. + 4. * i as f32), 0.007, 24.],
                [2.15, 0.012, 0.112],
                0xfab83e,
            );
        }
        bank(
            snow,
            vec3(s * 45., 0., 19.36),
            vec3(s * 87.8, 0., 19.36),
            1.08,
            0.96,
        );
        for z in [20.32, 27.68] {
            b.paint
                .block([s * 70., 0.004, z], [51.8, 0.007, 0.108], IVORY);
        }
    }
    set.bake(asphalt);
    // A salted, ploughed apron gives way to packed corduroy. The surface
    // is flush with the public road and with the floor used by the actors.
    for z in [22., 26.] {
        for s in [-1., 1.] {
            b.paint
                .block([0., 0.003, z + s * 0.712], [87.98, 0.004, 0.31], 0x535860);
        }
    }
    for i in 0..grid.width {
        for j in 0..grid.height {
            let p = center(i, j);
            match grid.get_content(i, j) {
                SnowTrail => {
                    let through = j == 10 || j == 14;
                    let turn = if through {
                        Quat::from_rotation_y(-FRAC_PI_2)
                    } else {
                        Quat::IDENTITY
                    };
                    let place = |x, z| p + turn * vec3(x, 0., z);
                    groom(snow, place, through);
                    // Dyed snow guide marks stay flush with the travelling
                    // surface, including at junctions and the loading gates.
                    if through && !grid.waiting_spaces.contains(&(i, j)) {
                        for side in [-1., 1.] {
                            let a = place(side * 1.688, -1.306);
                            let z = place(side * 1.688, 1.306);
                            beam(&mut b.paint, a, z, 0.084, 0.012, 0x72a5be);
                        }
                    }
                    if grid.waiting_spaces.contains(&(i, j)) {
                        forecourt::waiting_space(&mut b.paint, p);
                    }
                    if through && i % 4 == 2 {
                        chevron(b, p, turn, BLUE);
                    }
                }
                CanopyColumn => foot(b, p),
                SledBay => {
                    let pad = center(i - 1, j);
                    let x = pad.x - SLED_POST;
                    for z in [-SLED_LEGS, SLED_LEGS] {
                        foot(b, vec3(x, 0., pad.z + z));
                    }
                    b.fixtures
                        .block([x, 2.86, pad.z], [0.217, 0.23, 2.65], DARK);
                    for side in [-1., 1.] {
                        let mut rack = vec3(x + side * 0.12, 2.86, pad.z);
                        b.fixtures
                            .block(rack.to_array(), [0.063, 0.596, 1.327], BLUE);
                        rack.x += side * 0.037;
                        decal(
                            b,
                            &format!("S{:02}", (i - 2) / 4),
                            rack,
                            vec2(1.09, 0.41),
                            Quat::from_rotation_y(side * FRAC_PI_2),
                            SNOW,
                        );
                    }
                    let a = p - Vec3::Z * 2.;
                    let e = p + Vec3::Z * 2.;
                    snow.quad(
                        [
                            a - Vec3::X * 2.,
                            e - Vec3::X * 2.,
                            e + Vec3::X * 2.,
                            a + Vec3::X * 2.,
                        ],
                        [linear(0xa9c5d9); 4],
                    );
                    for side in [-1., 1.] {
                        b.paint
                            .block([p.x + 1.41 * side, 0.009, p.z], [0.148, 0.014, 4.33], BLUE);
                        b.paint.block(
                            [p.x + side * 0.507, 0.003, p.z],
                            [0.09, 0.005, 4.],
                            0x97b0c9,
                        );
                    }
                    chevron(b, p - Vec3::Z * 2.81, Quat::IDENTITY, CORAL);
                    let label = format!("S{:02}", (i - 2) / 4);
                    decal(
                        b,
                        &label,
                        p + vec3(0., 0.018, 1.71),
                        vec2(1.85, 0.46),
                        Quat::from_rotation_x(-FRAC_PI_2),
                        BLUE,
                    );
                }
                _ => {}
            }
        }
    }
    for deck in shelters(&center) {
        if deck.sled {
            let name = if crate::live::preview::option("lang=fr-CA") {
                "MOTONEIGES"
            } else {
                "SLEDS"
            };
            shelter(set, deck, &[-SLED_POST - 0.89], name);
        } else {
            shelter(set, deck, &[-12., -4., 4., 12.], "FROSTPEAK");
        }
    }
    for group in [7, 15] {
        let p = center(group, 7);
        for side in [-1., 1.] {
            let mid = p + vec3(12. * side, 1.87, 0.22);
            b.fixtures.block(mid.to_array(), [0.84, 0.84, 0.14], BLUE);
            decal(
                b,
                "P",
                mid + Vec3::Z * 0.079,
                vec2(0.55, 0.58),
                Quat::IDENTITY,
                IVORY,
            );
        }
    }
    // A striped crossing leaves the gap between roof sections unobstructed.
    for i in 0..13 {
        let z = 4.31 + i as f32 * 1.196;
        b.paint.block([2., 0.006, z], [2.72, 0.01, 0.527], 0xd6cfb6);
    }
    for x in [-28., -12., 4., 20., 36.] {
        chevron(
            b,
            vec3(x, 0., 16.3),
            Quat::from_rotation_y(-FRAC_PI_2),
            IVORY,
        );
        for z in [12.3, 19.75] {
            b.fixtures
                .block([x + 0.68, 0.003, z], [0.791, 0.006, 0.412], 0x242d31);
            for i in 0..10 {
                b.paint.block(
                    [x + 0.34 + i as f32 * 0.075, 0.009, z],
                    [0.023, 0.008, 0.401],
                    0x666c70,
                );
            }
        }
    }
}

/// Two grooves and a compacted belt between feathered shoulders. The
/// ski and track centres follow the same dimensions as the snowmobile.
fn groom(snow: &mut Surface, place: impl Fn(f32, f32) -> Vec3, through: bool) {
    let stops = [
        (-2., 0xe3eef6),
        (-1.64, 0xb8cfe1),
        (-0.624, 0xc3d9e9),
        (-0.565, 0x91b1c8),
        (-0.456, 0x91b1c8),
        (-0.388, 0xc1d9e9),
        (-0.209, 0xbcd5e5),
        (-0.189, 0x98b7cc),
        (0.189, 0x98b7cc),
        (0.209, 0xbcd5e5),
        (0.388, 0xc1d9e9),
        (0.456, 0x91b1c8),
        (0.565, 0x91b1c8),
        (0.624, 0xc3d9e9),
        (1.64, 0xb8cfe1),
        (2., 0xe3eef6),
    ];
    let tone = |c| linear(c) * if through { 1. } else { 1.067 };
    for strip in stops.windows(2) {
        let [(x, c), (y, d)] = [strip[0], strip[1]];
        snow.quad(
            [place(x, -2.), place(x, 2.), place(y, 2.), place(y, -2.)],
            [tone(c), tone(c), tone(d), tone(d)],
        );
    }
}

fn chevron(b: &mut Block, p: Vec3, q: Quat, color: u32) {
    for side in [-1., 1.] {
        let a = p + q * vec3(side * 0.53, 0.012, 0.28);
        let z = p + q * vec3(0., 0.012, -0.41);
        beam(&mut b.paint, a, z, 0.161, 0.012, color);
    }
}

fn foot(b: &mut Block, p: Vec3) {
    let (x, z) = (p.x, p.z);
    for (y, w, h, c) in [
        (0.21, 0.627, 0.42, 0x919394),
        (0.458, 0.488, 0.077, DARK),
        (2.118, 0.33, 3.29, TIMBER),
    ] {
        b.walls.block([x, y, z], [w, h, w], c);
    }
    for h in [0.6, 1.52, 3.285] {
        b.fixtures.block([x, h, z], [0.355, 0.179, 0.355], DARK);
        for side in [-1., 1.] {
            b.fixtures.rod(
                vec3(x + side * 0.082, h, z + 0.177),
                vec3(x + side * 0.082, h, z + 0.194),
                0.022,
                0xc8c7bf,
            );
        }
    }
}

fn shelter(set: &mut Resort, deck: Shelter, bents: &[f32], name: &str) {
    let Shelter { mid, size, sled } = deck;
    let (w, d) = (size.x, size.y);
    let mut b = Block::default();
    let z = if sled { 0. } else { -2.26 };
    let p = |x, y, z| mid + vec3(x, y, z);
    let left = -w * 0.5;
    let right = w * 0.5;
    let roof = |z| HEIGHT - z * PITCH;
    for &x in bents {
        let anchor = p(x, if sled { 3.37 } else { 2.47 }, z);
        if sled {
            b.timber.block(
                p(x, 3.42, 0.).to_array(),
                [0.363, 0.281, 2. * SLED_LEGS + 0.376],
                TIMBER,
            );
            for side in [-1., 1.] {
                let a = p(x, 3.346, side * SLED_LEGS);
                let end = p(x + 3.285, roof(side * SLED_LEGS) - 0.269, side * SLED_LEGS);
                beam(&mut b.fixtures, a, end, 0.16, 0.218, DARK);
                beam(
                    &mut b.timber,
                    end,
                    p(x - 0.957, roof(side * SLED_LEGS) - 0.267, side * SLED_LEGS),
                    0.189,
                    0.177,
                    TIMBER,
                );
            }
        }
        for sign in [-1., 1.] {
            let edge = sign * (d * 0.5 - 0.27);
            let end = p(x, roof(edge) - 0.315, edge);
            beam(&mut b.timber, anchor, end, 0.202, 0.218, COPPER);
            beam(
                &mut b.fixtures,
                anchor,
                end.lerp(anchor, 0.846),
                0.223,
                0.235,
                DARK,
            );
        }
        if sled {
            b.timber
                .block(p(x, 3.861, z).to_array(), [0.32, 0.882, 0.32], TIMBER);
        } else {
            b.timber
                .block(p(x, 3.46, z).to_array(), [0.32, 1.86, 0.32], TIMBER);
        }
        beam(
            &mut b.timber,
            p(x, roof(-d * 0.5) - 0.29, -d * 0.5),
            p(x, roof(d * 0.5) - 0.29, d * 0.5),
            0.29,
            0.38,
            TIMBER,
        );
    }
    for s in [-1., 1.] {
        let v = s * (d * 0.5 - 0.13);
        b.timber
            .block(p(0., roof(v) - 0.22, v).to_array(), [w, 0.44, 0.27], BARK);
        b.fixtures.block(
            p(0., roof(v) - 0.027, v).to_array(),
            [w + 0.06, 0.12, 0.34],
            DARK,
        );
        b.timber.block(
            p(0., roof(v) - 0.35, v).to_array(),
            [w, 0.066, 0.31],
            COPPER,
        );
        b.fixtures.block(
            p(0., roof(v) - 0.27, v + s * 0.183).to_array(),
            [3.44, 0.47, 0.082],
            BLUE,
        );
        decal(
            &mut b,
            name,
            p(0., roof(v) - 0.263, v + s * 0.228),
            vec2(3.08, 0.26),
            Quat::from_rotation_y(if s > 0. { 0. } else { PI }),
            SNOW,
        );
        for i in 0..(w * 0.68) as i32 {
            let x = left + 0.44 + i as f32 * 1.438;
            let end = p(x, roof(v) - 0.447, v - 0.18 * s);
            b.lights.rod(end, end - Vec3::Y * 0.048, 0.046, 0xffcd72);
        }
    }
    b.timber.add(
        Cuboid::default().into(),
        p(0., 4.4, 0.),
        vec3(w, 0.18, d),
        Quat::from_rotation_x(PITCH.atan()),
        TIMBER,
    );
    for i in 0..(w / 0.32) as i32 {
        let x = left + 0.32 * i as f32;
        beam(
            &mut b.timber,
            p(x, roof(-d * 0.496) - 0.205, -d * 0.496),
            p(x, roof(d * 0.496) - 0.205, d * 0.496),
            0.017,
            0.033,
            0x693a27,
        );
    }
    for i in 0..(w / 3.7) as i32 {
        let x = left + 2. + i as f32 * 3.87;
        b.lights
            .block(p(x, 4.09, 0.).to_array(), [1.24, 0.042, 0.134], 0xffedbc);
    }
    // The lip is present in the wide, well before anyone stands below it.
    let mut snow = Surface::default();
    let steps = (w * 3.).ceil() as i32;
    let mut old: Option<[Vec3; 8]> = None;
    for i in 0..=steps {
        let x = left + (right - left) * i as f32 / steps as f32;
        let edge = d * 0.5;
        let h = 0.34 + 0.058 * (1.383 * x).sin() + 0.024 * (x * 6.01).cos();
        let roll = 0.11 + 0.035 * (x * 3.81).sin();
        let section = [
            (-edge, 0.),
            (-edge - roll, h * 0.52),
            (-edge + 0.17, h * 0.9),
            (-edge * 0.71, h),
            (0.28, h + 0.07),
            (edge * 0.83, h + 0.055),
            (edge + roll, h * 0.62),
            (edge, 0.),
        ]
        .map(|(z, y)| p(x, roof(z) + y, z));
        if let Some(prev) = old {
            for j in 0..7 {
                let light = linear(if j == 0 || j == 6 { SHADE } else { SNOW });
                snow.quad(
                    [prev[j], prev[j + 1], section[j + 1], section[j]],
                    [light; 4],
                );
            }
        }
        if i == 0 || i == steps {
            for j in 0..3 {
                let mut q = [section[j], section[j + 1], section[6 - j], section[7 - j]];
                if i == 0 {
                    q.reverse();
                }
                snow.quad(q, [linear(0xe2edf7); 4]);
            }
        }
        old = Some(section);
    }
    let roof_mesh = set.meshes.add(snow.blended(4.5, 0.71));
    set.parent
        .spawn((
            Transform::default(),
            Visibility::Inherited,
            Roof,
            crate::live::lighting::SiteLighting,
            Obstacle::new(p(0., 4.32, 0.), w, 1.25, d),
        ))
        .with_children(|frame| {
            frame.spawn((Mesh3d(roof_mesh), MeshMaterial3d(set.snow.clone())));
            bake(b, frame, set.meshes, set.materials, set.server);
        });
}

#[test]
fn snow_stays_out_of_the_shelters_and_reaches_the_crossing() {
    let center = |x: i32, y: i32| vec3(x as f32 * 4. - 42., 0., 34. - y as f32 * 4.);
    let roofs = shelters(center);
    let under = |p| roofs.iter().any(|r| r.covers(p));
    for x in [5, 7, 9, 13, 15, 17] {
        assert!(under(center(x, 6)) && under(center(x, 7)));
    }
    for x in [6, 10, 14, 18] {
        assert!(under(center(x, 12)) && under(center(x - 1, 12)));
        assert!(!under(center(x, 12) + Vec3::Y * 5.5));
    }
    assert!(!under(center(11, 6)) && !under(center(10, 10)));
}

#[test]
fn snow_sheds_clear_the_approaches_and_meet_the_mountain() {
    for side in [-1., 1.] {
        let mut block = Block::default();
        gallery(&mut block, side);
        for batch in [
            block.walls,
            block.stone,
            block.timber,
            block.paint,
            block.lights,
        ] {
            for triangle in batch.0.unwrap().triangles().unwrap() {
                let [a, b, c] = triangle.vertices;
                let lo = a.min(b).min(c);
                let hi = a.max(b).max(c);
                assert!(lo.y > 4.5 || hi.z <= 20. || lo.z >= 28. || lo.x >= 95. || hi.x <= -95.);
            }
        }
        for z in 18..=30 {
            assert!(mountain::ground(side * 94., z as f32) < 0.);
            assert!(mountain::ground(side * 108., z as f32) > 6.4);
        }
    }
}
