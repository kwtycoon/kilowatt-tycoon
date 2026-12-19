//! Cable theft / robber systems
//!
//! At random intervals (higher chance at night), a robber spawns at a random
//! map edge, walks directly to a charger (ignoring roads/pathfinding), steals
//! the cable, then flees to a different random edge and despawns.

use super::walking::{self, ARRIVAL_THRESHOLD};
use bevy::prelude::*;
use rand::Rng;

use super::incident::{self, IncidentAccess};
use crate::audio::{PlaySfx, SfxKind};
use crate::components::BelongsToSite;
use crate::components::charger::{Charger, FaultType};
use crate::components::robber::{ROBBER_NAMES, Robber, RobberPhase, RobberVariant, StolenCable};
use crate::resources::{GameClock, ImageAssets, MultiSiteManager};
use crate::systems::scene::SecuritySystemVisual;
use crate::systems::sprite::{
    RobberLootBubble, SecurityAlertBubble, StealingSparkVfx, StolenCableSprite, TheftAlarmVfx,
};

/// Base probability of a cable theft per game-hour per site.
const BASE_THEFT_CHANCE_PER_HOUR: f32 = 0.008;

/// Night-time multiplier (10 PM - 5 AM) — 4x higher chance at night.
const NIGHT_MULTIPLIER: f32 = 4.0;

/// Minimum stealing duration in game seconds (30 minutes).
const STEAL_DURATION_MIN: f32 = 1800.0;
/// Maximum stealing duration in game seconds (1 hour 15 minutes).
const STEAL_DURATION_MAX: f32 = 4500.0;

/// Legacy tracker — kept as a resource for compatibility but no longer drives
/// guaranteed daily robberies. Robbery is now purely probabilistic.
#[derive(Resource, Default)]
pub struct DailyRobberyTracker {
    pub robbery_triggered_today: bool,
    pub last_day: u32,
}

// ─────────────────────────────────────────────────────
//  cable_theft_system — random trigger
// ─────────────────────────────────────────────────────

/// Periodically checks whether a robber should spawn at each site.
/// Spawn chance scales with site challenge level and is reduced by security
/// systems and full anti-theft cable coverage.
pub fn cable_theft_system(
    mut commands: Commands,
    chargers: Query<(Entity, &Charger, &GlobalTransform, &BelongsToSite)>,
    existing_robbers: Query<&Robber>,
    targets: Query<(&crate::components::HackerTarget, &crate::components::Hacker)>,
    access: IncidentAccess,
    game_clock: Res<GameClock>,
    time: Res<Time>,
    multi_site: Res<MultiSiteManager>,
    image_assets: Res<ImageAssets>,
    images: Res<Assets<Image>>,
    mut robbery_tracker: ResMut<DailyRobberyTracker>,
    tutorial_state: Option<Res<crate::resources::TutorialState>>,
) {
    if game_clock.is_paused() {
        return;
    }

    if tutorial_state.as_ref().is_some_and(|ts| ts.is_active()) {
        return;
    }

    let delta_hours = (time.delta_secs() * game_clock.speed.multiplier()) / 3600.0;
    if delta_hours <= 0.0 {
        return;
    }

    // Reset tracker on new day (informational only, no forced spawn)
    if game_clock.day != robbery_tracker.last_day {
        robbery_tracker.robbery_triggered_today = false;
        robbery_tracker.last_day = game_clock.day;
    }

    // Night boost
    let hour = game_clock.hour();
    let night_mult = if !(5..22).contains(&hour) {
        NIGHT_MULTIPLIER
    } else {
        1.0
    };

    let base_chance = BASE_THEFT_CHANCE_PER_HOUR * night_mult * delta_hours;
    if base_chance <= 0.0 {
        return;
    }

    let mut rng = rand::rng();

    let Some(viewed_id) = multi_site.viewed_site_id else {
        return;
    };
    let Some(site_state) = multi_site.owned_sites.get(&viewed_id) else {
        return;
    };
    let site_id = site_state.id;

    // Only one active robber globally at a time
    if existing_robbers.iter().next().is_some() {
        return;
    }

    // Scale by challenge level: level 1 = 0.25x, level 3 = 1.0x, level 5 = 1.5x
    let challenge_mult = match site_state.challenge_level {
        0..=1 => 0.25,
        2 => 0.6,
        3 => 1.0,
        4 => 1.25,
        _ => 1.5,
    };

    let mut site_chance = base_chance * challenge_mult;

    // Each security system multiplies spawn chance by 0.25 (diminishing returns)
    let cam_count = site_state.grid.security_system_count();
    if cam_count > 0 {
        site_chance *= 0.25_f32.powi(cam_count as i32);
    }

    // If ALL chargers at this site have anti-theft cables, further deter (0.5x)
    let site_chargers: Vec<&Charger> = chargers
        .iter()
        .filter(|(_, _, _, b)| b.site_id == site_id)
        .map(|(_, c, _, _)| c)
        .collect();
    if !site_chargers.is_empty() && site_chargers.iter().all(|c| c.anti_theft_cable) {
        site_chance *= 0.5;
    }

    // No robberies during the first 12 game-hours of Day 1 (grace period).
    if game_clock.day == 1 && game_clock.hour() < 12 {
        return;
    }

    // Day 1 guarantee: force a robber unless there's a security system
    let force_spawn =
        game_clock.day == 1 && !robbery_tracker.robbery_triggered_today && cam_count == 0;

    if !force_spawn && rng.random::<f32>() >= site_chance {
        return;
    }

    // Find eligible chargers at this site (not faulted, not disabled, not actively charging)
    let eligible: Vec<(Entity, &Charger, Vec3)> = chargers
        .iter()
        .filter(|(e, c, _, b)| {
            access.exposed(site_state, *e, c, b)
                && !targets.iter().any(|(target, hacker)| {
                    target.0 == *e
                        && matches!(
                            hacker.phase,
                            crate::components::HackerPhase::Infiltrating
                                | crate::components::HackerPhase::Hacking
                        )
                })
        })
        .map(|(e, c, gt, _)| (e, c, gt.translation()))
        .collect();

    if eligible.is_empty() {
        return;
    }

    // Pick a random charger
    let idx = rng.random_range(0..eligible.len());
    let (target_entity, target_charger, charger_world_pos) = eligible[idx];
    let charger_target = charger_world_pos.truncate();

    // Pick random variant, name
    let variant = if rng.random::<bool>() {
        RobberVariant::Black
    } else {
        RobberVariant::Pink
    };
    let name = ROBBER_NAMES[rng.random_range(0..ROBBER_NAMES.len())];

    // Walking sprite for this variant
    let walking_image = match variant {
        RobberVariant::Black => image_assets.character_robber_walking.clone(),
        RobberVariant::Pink => image_assets.character_robber_walking_pink.clone(),
    };

    let robber_size = crate::resources::sprite_metadata::robber_world_size();
    let scale = if let Some(image) = images.get(&walking_image) {
        robber_size.scale_for_image(image)
    } else {
        0.35
    };

    let steal_duration = rng.random_range(STEAL_DURATION_MIN..=STEAL_DURATION_MAX);

    // Random spawn position on a map edge
    let spawn_pos = incident::edge_position(&mut rng, Some(site_state));

    // Spawn robber (NOT as child of site root — free-floating in world space)
    let charger_id = target_charger.id.clone();
    commands.spawn((
        Robber {
            target_charger: target_entity,
            phase: RobberPhase::WalkingToCharger,
            steal_timer: steal_duration,
            move_target: charger_target,
            name,
            variant,
            anim_timer: 0.0,
            base_y: spawn_pos.y,
        },
        Sprite::from_image(walking_image),
        Transform::from_xyz(spawn_pos.x, spawn_pos.y, 15.0).with_scale(Vec3::splat(scale)),
        GlobalTransform::default(),
        BelongsToSite { site_id },
    ));

    robbery_tracker.robbery_triggered_today = true;

    info!(
        "\"{}\" ({:?}) spawned at ({:.0},{:.0}), targeting charger {} at ({:.0},{:.0})",
        name, variant, spawn_pos.x, spawn_pos.y, charger_id, charger_target.x, charger_target.y,
    );
}

// ─────────────────────────────────────────────────────
//  robber_movement_system — direct walk (no pathfinding)
// ─────────────────────────────────────────────────────

/// Move robbers in a straight line toward their `move_target`.
/// Applies a walking animation: vertical bobbing + horizontal flip + slight sway,
/// inspired by the security camera swivel animation.
pub fn robber_movement_system(
    time: Res<Time>,
    game_clock: Res<GameClock>,
    mut query: Query<(&mut Robber, &mut Transform, Option<&mut StolenCable>)>,
) {
    if game_clock.is_paused() {
        return;
    }

    let dt = time.delta_secs();
    let speed_multiplier = game_clock.speed.visual_multiplier();

    for (mut robber, mut transform, loot) in query.iter_mut() {
        // Only move during walking / fleeing phases
        if robber.phase != RobberPhase::WalkingToCharger && robber.phase != RobberPhase::Fleeing {
            // Reset tilt when not walking (e.g. during Stealing phase)
            transform.rotation = Quat::IDENTITY;
            continue;
        }

        // Give the thief time to take the weight before setting off.
        // Keep the loaded run near 4.4 m/s at normal speed. Unsuccessful
        // attempts still turn and flee immediately.
        let (dt, speed) = if let Some(mut loot) = loot {
            loot.elapsed += dt;
            if loot.elapsed <= StolenCable::PICKUP {
                continue;
            }
            (
                dt.min(loot.elapsed - StolenCable::PICKUP),
                0.88 * game_clock.speed.drama_multiplier(),
            )
        } else {
            (dt, speed_multiplier)
        };
        let actor = &mut *robber;
        walking::step(
            &mut transform,
            &mut actor.base_y,
            &mut actor.anim_timer,
            actor.move_target,
            dt,
            speed,
        );
    }
}

// ─────────────────────────────────────────────────────
//  robber_arrival_system
// ─────────────────────────────────────────────────────

/// Detect when robber reaches the charger and start stealing.
pub fn robber_arrival_system(
    mut commands: Commands,
    mut robbers: Query<(Entity, &mut Robber, &Transform)>,
    chargers: Query<&GlobalTransform, (With<Charger>, Without<Robber>)>,
    image_assets: Res<ImageAssets>,
    images: Res<Assets<Image>>,
    mut sfx_writer: MessageWriter<PlaySfx>,
) {
    for (entity, mut robber, robber_transform) in robbers.iter_mut() {
        if robber.phase != RobberPhase::WalkingToCharger {
            continue;
        }

        // Check distance to target
        let current = robber_transform.translation.truncate();
        if current.distance(robber.move_target) > ARRIVAL_THRESHOLD {
            continue;
        }

        // Transition to Stealing phase
        robber.phase = RobberPhase::Stealing;

        // Switch to stealing sprite (variant-specific)
        let stealing_image = match robber.variant {
            RobberVariant::Black => image_assets.character_robber_stealing.clone(),
            RobberVariant::Pink => image_assets.character_robber_stealing_pink.clone(),
        };
        commands
            .entity(entity)
            .insert(Sprite::from_image(stealing_image));

        // Spawn TheftAlarmVfx + StealingSparkVfx on the charger
        if let Ok(charger_gt) = chargers.get(robber.target_charger) {
            let pos = charger_gt.translation();

            // Red alarm flash
            let vfx_image = image_assets.vfx_light_pulse_red.clone();
            let vfx_size = crate::resources::sprite_metadata::vfx_world_size(
                crate::resources::VfxType::UrgentPulse,
            );
            let vfx_scale = if let Some(image) = images.get(&vfx_image) {
                vfx_size.scale_for_image(image)
            } else {
                1.0
            };

            commands.spawn((
                Sprite::from_image(vfx_image),
                Transform::from_xyz(pos.x, pos.y, 11.0).with_scale(Vec3::splat(vfx_scale)),
                TheftAlarmVfx {
                    charger_entity: robber.target_charger,
                    flash_time: 0.0,
                },
            ));

            // Yellow spark VFX on top of charger
            let spark_image = image_assets.vfx_light_pulse_yellow.clone();
            commands.spawn((
                Sprite::from_image(spark_image),
                Transform::from_xyz(pos.x, pos.y + 20.0, 12.0).with_scale(Vec3::splat(0.8)),
                StealingSparkVfx {
                    charger_entity: robber.target_charger,
                    spark_time: 0.0,
                },
            ));
        }

        // Play alarm sound (platform-abstracted via PlaySfx event)
        sfx_writer.write(PlaySfx(SfxKind::AlarmTheft));

        info!(
            "\"{}\" arrived at charger, cutting cable (stealing for {:.0}s)",
            robber.name, robber.steal_timer
        );
    }
}

// ─────────────────────────────────────────────────────
//  robber_stealing_system
// ─────────────────────────────────────────────────────

/// Count down the steal timer and inject CableTheft fault when done.
pub fn robber_stealing_system(
    mut commands: Commands,
    mut robbers: Query<(Entity, &mut Robber, &BelongsToSite)>,
    mut chargers: Query<(&mut Charger, &BelongsToSite)>,
    access: IncidentAccess,
    game_clock: Res<GameClock>,
    time: Res<Time>,
    image_assets: Res<ImageAssets>,
    images: Res<Assets<Image>>,
    alarm_vfx: Query<(Entity, &TheftAlarmVfx)>,
    spark_vfx: Query<(Entity, &StealingSparkVfx)>,
    multi_site: Res<MultiSiteManager>,
    security_cameras: Query<(&GlobalTransform, &BelongsToSite), With<SecuritySystemVisual>>,
    tutorial_state: Option<Res<crate::resources::TutorialState>>,
) {
    if game_clock.is_paused() {
        return;
    }

    if tutorial_state.as_ref().is_some_and(|ts| ts.is_active()) {
        return;
    }

    let delta = time.delta_secs() * game_clock.speed.multiplier();

    let mut rng = rand::rng();

    for (entity, mut robber, belongs) in robbers.iter_mut() {
        if !matches!(
            robber.phase,
            RobberPhase::WalkingToCharger | RobberPhase::Stealing
        ) {
            continue;
        }
        // Recheck on every step, including the final tick. A guard, new
        // reservation, removed charger or wrong site ends this attempt.
        let mut theft_succeeded = false;
        if let Some(site) = multi_site.get_site(belongs.site_id)
            && let Ok((mut charger, owner)) = chargers.get_mut(robber.target_charger)
            && access.exposed(site, robber.target_charger, &charger, owner)
        {
            if robber.phase != RobberPhase::Stealing {
                continue;
            }
            robber.steal_timer -= delta;
            if robber.steal_timer > 0. {
                continue;
            }
            theft_succeeded = rng.random::<f32>() < incident::vulnerability(&charger, site);
            if theft_succeeded {
                incident::damage(
                    &mut charger,
                    FaultType::CableTheft,
                    game_clock.total_game_time,
                );
                info!("{} stole cable from charger {}", robber.name, charger.id);
            }
        }

        // Despawn alarm + spark VFX
        for (vfx_entity, vfx) in alarm_vfx.iter() {
            if vfx.charger_entity == robber.target_charger {
                commands.entity(vfx_entity).try_despawn();
            }
        }
        for (vfx_entity, vfx) in spark_vfx.iter() {
            if vfx.charger_entity == robber.target_charger {
                commands.entity(vfx_entity).try_despawn();
            }
        }

        // Transition to fleeing — reset walk animation
        robber.phase = RobberPhase::Fleeing;
        robber.anim_timer = 0.0;

        robber.move_target =
            incident::edge_position(&mut rng, multi_site.get_site(belongs.site_id));

        // Switch back to walking sprite
        let walking_image = match robber.variant {
            RobberVariant::Black => image_assets.character_robber_walking.clone(),
            RobberVariant::Pink => image_assets.character_robber_walking_pink.clone(),
        };
        commands
            .entity(entity)
            .insert(Sprite::from_image(walking_image));

        if theft_succeeded {
            commands.entity(entity).insert(StolenCable::default());
            // Spawn stolen cable sprite (world-space, follows robber via update system)
            let cable_scale = if let Some(cable_img) = images.get(&image_assets.stolen_cable) {
                let w = cable_img.size().x as f32;
                18.0 / w // ~18 world units wide
            } else {
                0.01
            };
            commands.spawn((
                Sprite::from_image(image_assets.stolen_cable.clone()),
                Transform::from_xyz(0.0, 0.0, 14.5).with_scale(Vec3::splat(cable_scale)),
                GlobalTransform::default(),
                StolenCableSprite {
                    robber_entity: entity,
                },
            ));

            // Success speech bubble: "HAHA MY CABLE" in green
            commands.spawn((
                Text2d::new("HAHA MY CABLE"),
                TextFont {
                    font_size: FontSize::Px(18.0),
                    ..default()
                },
                TextColor(Color::srgb(0.1, 1.0, 0.1)),
                Transform::from_xyz(0.0, 48.0, 20.0),
                GlobalTransform::default(),
                RobberLootBubble {
                    robber_entity: entity,
                    lifetime: 0.0,
                },
            ));
        } else {
            // Failure speech bubble: "DARN" in red
            commands.spawn((
                Text2d::new("DARN"),
                TextFont {
                    font_size: FontSize::Px(22.0),
                    ..default()
                },
                TextColor(Color::srgb(1.0, 0.1, 0.1)),
                Transform::from_xyz(0.0, 48.0, 20.0),
                GlobalTransform::default(),
                RobberLootBubble {
                    robber_entity: entity,
                    lifetime: 0.0,
                },
            ));

            // If security system helped deter, flash an alert near the camera
            let has_security = multi_site
                .get_site(belongs.site_id)
                .map(|s| s.grid.has_security_system())
                .unwrap_or(false);
            if has_security
                && let Some((cam_gt, _)) = security_cameras
                    .iter()
                    .find(|(_, cam_site)| cam_site.site_id == belongs.site_id)
            {
                let cam_pos = cam_gt.translation();
                commands.spawn((
                    Text2d::new("SECURITY ALERT"),
                    TextFont {
                        font_size: FontSize::Px(16.0),
                        ..default()
                    },
                    TextColor(Color::srgba(0.2, 1.0, 0.4, 1.0)),
                    Transform::from_xyz(cam_pos.x, cam_pos.y + 40.0, 20.0),
                    GlobalTransform::default(),
                    SecurityAlertBubble {
                        lifetime: 0.0,
                        max_lifetime: 2.5,
                    },
                ));
            }
        }

        info!(
            "\"{}\" fleeing to ({:.0},{:.0})",
            robber.name, robber.move_target.x, robber.move_target.y
        );
    }
}

// ─────────────────────────────────────────────────────
//  robber_flee_arrival_system
// ─────────────────────────────────────────────────────

/// Detect when a fleeing robber reaches the exit edge and mark for cleanup.
pub fn robber_flee_arrival_system(mut robbers: Query<(&Transform, &mut Robber)>) {
    for (transform, mut robber) in robbers.iter_mut() {
        if robber.phase != RobberPhase::Fleeing {
            continue;
        }

        let current = transform.translation.truncate();
        if current.distance(robber.move_target) <= ARRIVAL_THRESHOLD {
            robber.phase = RobberPhase::Gone;
            info!("Robber reached exit edge, ready for cleanup");
        }
    }
}

// ─────────────────────────────────────────────────────
//  robber_cleanup_system
// ─────────────────────────────────────────────────────

/// Despawn robber entities that have finished fleeing.
pub fn robber_cleanup_system(mut commands: Commands, robbers: Query<(Entity, &Robber)>) {
    for (entity, robber) in robbers.iter() {
        if robber.phase == RobberPhase::Gone {
            commands.entity(entity).try_despawn();
            info!("Robber entity cleaned up");
        }
    }
}
