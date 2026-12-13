//! Hacker incidents at a transformer or individual charging station.
//!
//! At random intervals (higher chance at night), a hacker spawns at a random
//! map edge, walks directly to infrastructure, hacks for a duration, then
//! attempts an overload, price override or physical cut to one lead.

use super::incident::{self, IncidentAccess};
use super::walking::{self, ARRIVAL_THRESHOLD};
use bevy::prelude::*;
use rand::Rng;
use rand::prelude::IndexedRandom;

use crate::audio::{PlaySfx, SfxKind};
use crate::components::hacker::{
    HACKER_NAMES, Hacker, HackerAttackType, HackerPhase, HackerVariant,
};
use crate::components::{
    BelongsToSite, Charger, FaultType, HackerTarget, Robber, RobberPhase, SeveredCable,
};
use crate::events::{ChargerFaultEvent, HackerAttackEvent, HackerDetectedEvent};
use crate::resources::{
    AGENTIC_SOC_TERMINATE_SECS, GameClock, ImageAssets, MultiSiteManager, SiteGrid, SiteState,
    StructureSize,
};
use crate::systems::sprite::{HackerLootBubble, HackingGlitchVfx};

/// Base probability of a hack attempt per game-hour per site.
const BASE_HACK_CHANCE_PER_HOUR: f32 = 0.005;

/// Night-time multiplier (10 PM – 5 AM).
const NIGHT_MULTIPLIER: f32 = 3.0;

/// Minimum hacking duration in game seconds (15 minutes).
const HACK_DURATION_MIN: f32 = 900.0;

/// Physical attack duration in the slower incident clock.
pub const CABLE_CUT_DURATION: f32 = 900.0;
/// Maximum hacking duration in game seconds (45 minutes).
const HACK_DURATION_MAX: f32 = 2700.0;

/// Duration of the overload effect in game seconds (30 minutes).
/// Intentionally longer than the price slash so the boosted power density has
/// enough drama-time to heat the transformer to ignition.
const OVERLOAD_EFFECT_DURATION: f32 = 1800.0;

/// Duration of the price slash effect in game seconds (15 minutes).
const PRICE_SLASH_EFFECT_DURATION: f32 = 900.0;

/// Slashed price in $/kWh.
const HACKED_PRICE: f32 = 0.01;

/// Power density override during a TransformerOverload hack.
/// The player slider caps at 2.0 (200%); the hacker pushes beyond that.
pub const HACKER_OVERLOAD_POWER_DENSITY: f32 = 2.5;

/// Tracks whether a hack has been triggered today (informational).
#[derive(Resource, Default)]
pub struct DailyHackerTracker {
    pub hack_triggered_today: bool,
    pub last_day: u32,
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct HackerTargets<'w, 's> {
    access: IncidentAccess<'w, 's>,
    chargers: Query<'w, 's, (Entity, &'static Charger, &'static BelongsToSite)>,
    thieves: Query<'w, 's, &'static Robber>,
}

impl HackerTargets<'_, '_> {
    /// Pick existing hardware first. An empty or fully occupied lot cannot
    /// produce an attack on a phantom pedestal at the centre of the map.
    fn choose(
        &self,
        site: &SiteState,
        rng: &mut impl Rng,
    ) -> Option<(HackerAttackType, Vec2, Option<Entity>)> {
        let chargers = self
            .chargers
            .iter()
            .filter_map(|(id, c, b)| {
                let (x, y) = c.grid_position?;
                if !self.access.exposed(site, id, c, b)
                    || self.thieves.iter().any(|r| {
                        r.target_charger == id
                            && matches!(
                                r.phase,
                                RobberPhase::WalkingToCharger | RobberPhase::Stealing
                            )
                    })
                {
                    return None;
                }
                Some((id, SiteGrid::grid_to_world(x, y) + site.world_offset()))
            })
            .collect::<Vec<_>>();
        if let Some(t) = site.grid.transformers.choose(rng)
            && (chargers.is_empty() || rng.random_range(0..3) == 0)
        {
            return Some((
                HackerAttackType::TransformerOverload,
                SiteGrid::multi_tile_center(t.pos.0, t.pos.1, StructureSize::TwoByTwo)
                    + site.world_offset(),
                None,
            ));
        }
        let &(id, pos) = chargers.choose(rng)?;
        let kind = if rng.random() {
            HackerAttackType::PriceSlash
        } else {
            HackerAttackType::CableCut
        };
        Some((kind, pos, Some(id)))
    }
}

// ─────────────────────────────────────────────────────
//  spawn helper (shared by probability + debug paths)
// ─────────────────────────────────────────────────────

fn spawn_hacker_entity(
    commands: &mut Commands,
    site: &SiteState,
    targets: &HackerTargets,
    image_assets: &ImageAssets,
    images: &Assets<Image>,
    tracker: &mut DailyHackerTracker,
) {
    let mut rng = rand::rng();

    let Some((attack_type, target_pos, charger)) = targets.choose(site, &mut rng) else {
        return;
    };
    let site_id = site.id;

    let variant = if rng.random::<bool>() {
        HackerVariant::Green
    } else {
        HackerVariant::Purple
    };
    let name = HACKER_NAMES[rng.random_range(0..HACKER_NAMES.len())];

    let walking_image = match variant {
        HackerVariant::Green => image_assets.character_hacker_walking_green.clone(),
        HackerVariant::Purple => image_assets.character_hacker_walking_purple.clone(),
    };
    let hacker_size = crate::resources::sprite_metadata::hacker_world_size();
    let scale = if let Some(image) = images.get(&walking_image) {
        hacker_size.scale_for_image(image)
    } else {
        0.35
    };

    let hack_duration = if attack_type == HackerAttackType::CableCut {
        CABLE_CUT_DURATION
    } else {
        rng.random_range(HACK_DURATION_MIN..=HACK_DURATION_MAX)
    };
    let spawn_pos = incident::edge_position(&mut rng, Some(site));

    let mut entity = commands.spawn((
        Hacker {
            target_site: site_id,
            target_pos,
            phase: HackerPhase::Infiltrating,
            attack_type,
            hack_timer: hack_duration,
            move_target: target_pos,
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

    if let Some(id) = charger {
        entity.insert(HackerTarget(id));
    }
    tracker.hack_triggered_today = true;

    info!(
        "Hacker \"{}\" ({:?}) spawned, attack: {:?}, targeting site {:?}",
        name, variant, attack_type, site_id,
    );
}

// ─────────────────────────────────────────────────────
//  hacker_spawn_system
// ─────────────────────────────────────────────────────

pub fn hacker_spawn_system(
    mut commands: Commands,
    existing_hackers: Query<&Hacker>,
    game_clock: Res<GameClock>,
    time: Res<Time>,
    multi_site: Res<MultiSiteManager>,
    image_assets: Res<ImageAssets>,
    images: Res<Assets<Image>>,
    mut tracker: ResMut<DailyHackerTracker>,
    targets: HackerTargets,
    tutorial_state: Option<Res<crate::resources::TutorialState>>,
) {
    if game_clock.is_paused() {
        return;
    }
    if tutorial_state.as_ref().is_some_and(|ts| ts.is_active()) {
        return;
    }

    if game_clock.campaign_day() <= 1 {
        return;
    }

    let delta_hours = (time.delta_secs() * game_clock.speed.multiplier()) / 3600.0;
    if delta_hours <= 0.0 {
        return;
    }

    if game_clock.day != tracker.last_day {
        tracker.hack_triggered_today = false;
        tracker.last_day = game_clock.day;
    }

    let hour = game_clock.hour();
    let night_mult = if !(5..22).contains(&hour) {
        NIGHT_MULTIPLIER
    } else {
        1.0
    };

    let base_chance = BASE_HACK_CHANCE_PER_HOUR * night_mult * delta_hours;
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

    if existing_hackers.iter().next().is_some() {
        return;
    }

    let challenge_mult = match site_state.challenge_level {
        0..=1 => 0.25,
        2 => 0.6,
        3 => 1.0,
        4 => 1.25,
        _ => 1.5,
    };

    let site_chance = base_chance * challenge_mult;

    if rng.random::<f32>() >= site_chance {
        return;
    }

    spawn_hacker_entity(
        &mut commands,
        site_state,
        &targets,
        &image_assets,
        &images,
        &mut tracker,
    );
}

// ─────────────────────────────────────────────────────
//  debug_spawn_hacker  (Shift+H — hidden cheat key)
// ─────────────────────────────────────────────────────

pub fn debug_spawn_hacker(
    mut commands: Commands,
    keyboard: Res<ButtonInput<KeyCode>>,
    existing_hackers: Query<Entity, With<Hacker>>,
    multi_site: Res<MultiSiteManager>,
    image_assets: Res<ImageAssets>,
    images: Res<Assets<Image>>,
    mut tracker: ResMut<DailyHackerTracker>,
    targets: HackerTargets,
    glitch_vfx: Query<Entity, With<crate::systems::sprite::HackingGlitchVfx>>,
    loot_bubbles: Query<Entity, With<crate::systems::sprite::HackerLootBubble>>,
) {
    let shift_held = keyboard.pressed(KeyCode::ShiftLeft) || keyboard.pressed(KeyCode::ShiftRight);
    if !shift_held || !keyboard.just_pressed(KeyCode::KeyH) {
        return;
    }

    let Some(viewed_id) = multi_site.viewed_site_id else {
        info!("Debug: no viewed site, cannot spawn hacker");
        return;
    };
    let Some(site_state) = multi_site.owned_sites.get(&viewed_id) else {
        info!("Debug: viewed site not in owned_sites");
        return;
    };

    for entity in &existing_hackers {
        commands.entity(entity).try_despawn();
    }
    for entity in &glitch_vfx {
        commands.entity(entity).try_despawn();
    }
    for entity in &loot_bubbles {
        commands.entity(entity).try_despawn();
    }

    spawn_hacker_entity(
        &mut commands,
        site_state,
        &targets,
        &image_assets,
        &images,
        &mut tracker,
    );

    info!("Debug: force-spawned hacker via Shift+H (cleared existing)");
}

// ─────────────────────────────────────────────────────
//  hacker_movement_system
// ─────────────────────────────────────────────────────

pub fn hacker_movement_system(
    time: Res<Time>,
    game_clock: Res<GameClock>,
    mut query: Query<(&mut Hacker, &mut Transform)>,
) {
    if game_clock.is_paused() {
        return;
    }

    let dt = time.delta_secs();
    let speed_multiplier = game_clock.speed.visual_multiplier();

    for (mut hacker, mut transform) in query.iter_mut() {
        if hacker.phase != HackerPhase::Infiltrating && hacker.phase != HackerPhase::Fleeing {
            transform.rotation = Quat::IDENTITY;
            continue;
        }

        let actor = &mut *hacker;
        walking::step(
            &mut transform,
            &mut actor.base_y,
            &mut actor.anim_timer,
            actor.move_target,
            dt,
            speed_multiplier,
        );
    }
}

// ─────────────────────────────────────────────────────
//  hacker_arrival_system
// ─────────────────────────────────────────────────────

pub fn hacker_arrival_system(
    mut commands: Commands,
    mut hackers: Query<(Entity, &mut Hacker, &Transform)>,
    image_assets: Res<ImageAssets>,
    images: Res<Assets<Image>>,
    mut sfx_writer: MessageWriter<PlaySfx>,
) {
    for (entity, mut hacker, hacker_transform) in hackers.iter_mut() {
        if hacker.phase != HackerPhase::Infiltrating {
            continue;
        }

        let current = hacker_transform.translation.truncate();
        if current.distance(hacker.move_target) > ARRIVAL_THRESHOLD {
            continue;
        }

        hacker.phase = HackerPhase::Hacking;

        let hacking_image = match hacker.variant {
            HackerVariant::Green => image_assets.character_hacker_hacking_green.clone(),
            HackerVariant::Purple => image_assets.character_hacker_hacking_purple.clone(),
        };
        commands
            .entity(entity)
            .insert(Sprite::from_image(hacking_image));

        // Green glitch VFX at hacker position
        let vfx_image = image_assets.vfx_light_pulse_yellow.clone();
        let vfx_size = crate::resources::sprite_metadata::vfx_world_size(
            crate::resources::VfxType::UrgentPulse,
        );
        let vfx_scale = if let Some(image) = images.get(&vfx_image) {
            vfx_size.scale_for_image(image)
        } else {
            1.0
        };

        let pos = hacker_transform.translation;
        commands.spawn((
            Sprite::from_image(vfx_image),
            Transform::from_xyz(pos.x, pos.y, 11.0).with_scale(Vec3::splat(vfx_scale)),
            HackingGlitchVfx {
                hacker_entity: entity,
                flash_time: 0.0,
            },
        ));

        sfx_writer.write(PlaySfx(SfxKind::AlarmTheft));

        info!(
            "\"{}\" arrived at target, hacking for {:.0}s ({:?})",
            hacker.name, hacker.hack_timer, hacker.attack_type
        );
    }
}

// ─────────────────────────────────────────────────────
//  hacker_attack_system
// ─────────────────────────────────────────────────────

pub fn hacker_attack_system(
    mut commands: Commands,
    mut hackers: Query<(Entity, &mut Hacker, &BelongsToSite, Option<&HackerTarget>)>,
    mut chargers: Query<(&mut Charger, &BelongsToSite)>,
    access: IncidentAccess,
    mut faults: MessageWriter<ChargerFaultEvent>,
    game_clock: Res<GameClock>,
    time: Res<Time>,
    image_assets: Res<ImageAssets>,
    mut multi_site: ResMut<MultiSiteManager>,
    glitch_vfx: Query<(Entity, &HackingGlitchVfx)>,
    mut attack_events: MessageWriter<HackerAttackEvent>,
    mut detected_events: MessageWriter<HackerDetectedEvent>,
    tutorial_state: Option<Res<crate::resources::TutorialState>>,
) {
    if game_clock.is_paused() {
        return;
    }
    if tutorial_state.as_ref().is_some_and(|ts| ts.is_active()) {
        return;
    }

    let mut rng = rand::rng();

    for (entity, mut hacker, belongs, target) in hackers.iter_mut() {
        if !matches!(
            hacker.phase,
            HackerPhase::Infiltrating | HackerPhase::Hacking
        ) {
            continue;
        }
        let site = multi_site.get_site(belongs.site_id);
        let cut = hacker.attack_type == HackerAttackType::CableCut;
        // Only old, site-wide synthetic price events can lack a charger.
        // Neither a missing target nor an entity recycled on another site
        // can turn a physical incident into a different kind of attack.
        let allowed = hacker.target_site == belongs.site_id
            && site.is_some_and(|site| match target {
                None => !cut,
                Some(t) => {
                    hacker.attack_type != HackerAttackType::TransformerOverload
                        && chargers
                            .get(t.0)
                            .is_ok_and(|(c, owner)| access.exposed(site, t.0, c, owner))
                }
            });
        if allowed {
            if hacker.phase != HackerPhase::Hacking {
                continue;
            }
            let rate = if cut {
                game_clock.speed.hack_multiplier()
            } else {
                game_clock.speed.multiplier()
            };
            hacker.hack_timer -= time.delta_secs() * rate;
            if hacker.hack_timer > 0. {
                continue;
            }
        }
        let attack_succeeded = allowed
            && site.is_some_and(|site| {
                let chance = if cut {
                    let Some((c, _)) = target.and_then(|t| chargers.get(t.0).ok()) else {
                        return false;
                    };
                    incident::vulnerability(c, site)
                } else {
                    site.site_upgrades.hack_success_chance()
                };
                rng.random::<f32>() < chance
            });

        if attack_succeeded {
            if let Some(site_state) = multi_site.get_site_mut(belongs.site_id) {
                match hacker.attack_type {
                    HackerAttackType::CableCut => {
                        let id = target.expect("validated charger target").0;
                        let (mut c, _) = chargers.get_mut(id).expect("validated charger");
                        incident::damage(
                            &mut c,
                            FaultType::CableDamage,
                            game_clock.total_game_time,
                        );
                        commands.entity(id).insert(SeveredCable);
                        faults.write(ChargerFaultEvent {
                            charger_entity: id,
                            charger_id: c.id.clone(),
                            fault_type: FaultType::CableDamage,
                            auto_remediated: false,
                        });
                    }
                    HackerAttackType::TransformerOverload => {
                        site_state.hacker_overload_remaining_secs = OVERLOAD_EFFECT_DURATION;
                        info!(
                            "\"{}\" hacked transformer overload on site {:?}!",
                            hacker.name, belongs.site_id
                        );
                    }
                    HackerAttackType::PriceSlash => {
                        site_state.service_strategy.pricing.hacker_price_override =
                            Some(HACKED_PRICE);
                        site_state
                            .service_strategy
                            .pricing
                            .hacker_price_override_remaining_secs = PRICE_SLASH_EFFECT_DURATION;
                        info!(
                            "\"{}\" slashed price to ${} on site {:?}!",
                            hacker.name, HACKED_PRICE, belongs.site_id
                        );
                    }
                }
            }

            attack_events.write(HackerAttackEvent {
                site_id: belongs.site_id,
                attack_type: hacker.attack_type,
                charger: target.map(|t| t.0),
            });

            let (text, color) = match hacker.attack_type {
                HackerAttackType::TransformerOverload => {
                    ("BURN IT DOWN", Color::srgb(1.0, 0.6, 0.1))
                }
                HackerAttackType::CableCut => ("CABLE CUT", Color::srgb(1., 0.5, 0.1)),
                HackerAttackType::PriceSlash => ("POWER TO THE PEOPLE", Color::srgb(0.1, 1.0, 0.1)),
            };

            commands.spawn((
                Text2d::new(text),
                TextFont {
                    font_size: FontSize::Px(18.0),
                    ..default()
                },
                TextColor(color),
                Transform::from_xyz(0.0, 48.0, 20.0),
                GlobalTransform::default(),
                HackerLootBubble {
                    hacker_entity: entity,
                    lifetime: 0.0,
                },
            ));
        } else {
            detected_events.write(HackerDetectedEvent {
                site_id: belongs.site_id,
                attack_type: hacker.attack_type,
                auto_blocked: false,
            });

            let text = if !allowed {
                "INTERRUPTED"
            } else {
                match hacker.attack_type {
                    HackerAttackType::TransformerOverload => "FIREWALLED",
                    HackerAttackType::PriceSlash => "ACCESS DENIED",
                    HackerAttackType::CableCut => "CABLE PROTECTED",
                }
            };

            commands.spawn((
                Text2d::new(text),
                TextFont {
                    font_size: FontSize::Px(22.0),
                    ..default()
                },
                TextColor(Color::srgb(1.0, 0.1, 0.1)),
                Transform::from_xyz(0.0, 48.0, 20.0),
                GlobalTransform::default(),
                HackerLootBubble {
                    hacker_entity: entity,
                    lifetime: 0.0,
                },
            ));

            info!(
                "\"{}\" hack attempt blocked ({:?})!",
                hacker.name, hacker.attack_type
            );
        }

        // Despawn glitch VFX
        for (vfx_entity, vfx) in glitch_vfx.iter() {
            if vfx.hacker_entity == entity {
                commands.entity(vfx_entity).try_despawn();
            }
        }

        hacker.phase = HackerPhase::Fleeing;
        hacker.anim_timer = 0.0;

        hacker.move_target =
            incident::edge_position(&mut rng, multi_site.get_site(belongs.site_id));

        let walking_image = match hacker.variant {
            HackerVariant::Green => image_assets.character_hacker_walking_green.clone(),
            HackerVariant::Purple => image_assets.character_hacker_walking_purple.clone(),
        };
        commands
            .entity(entity)
            .insert(Sprite::from_image(walking_image));

        info!(
            "\"{}\" fleeing to ({:.0},{:.0})",
            hacker.name, hacker.move_target.x, hacker.move_target.y
        );
    }
}

// ─────────────────────────────────────────────────────
//  hacker_flee_arrival_system
// ─────────────────────────────────────────────────────

pub fn hacker_flee_arrival_system(mut hackers: Query<(&Transform, &mut Hacker)>) {
    for (transform, mut hacker) in hackers.iter_mut() {
        if hacker.phase != HackerPhase::Fleeing {
            continue;
        }
        let current = transform.translation.truncate();
        if current.distance(hacker.move_target) <= ARRIVAL_THRESHOLD {
            hacker.phase = HackerPhase::Gone;
            info!("Hacker reached exit edge, ready for cleanup");
        }
    }
}

// ─────────────────────────────────────────────────────
//  hacker_cleanup_system
// ─────────────────────────────────────────────────────

pub fn hacker_cleanup_system(mut commands: Commands, hackers: Query<(Entity, &Hacker)>) {
    for (entity, hacker) in hackers.iter() {
        if hacker.phase == HackerPhase::Gone {
            commands.entity(entity).try_despawn();
            info!("Hacker entity cleaned up");
        }
    }
}

// ─────────────────────────────────────────────────────
//  hacker_effect_tick_system
// ─────────────────────────────────────────────────────

/// Ticks down active hacker effect timers and clears them when expired.
/// Also handles Agentic SOC auto-terminate (cancels effects after 5 game-min).
pub fn hacker_effect_tick_system(
    game_clock: Res<GameClock>,
    time: Res<Time>,
    mut multi_site: ResMut<MultiSiteManager>,
    mut detected_events: MessageWriter<HackerDetectedEvent>,
) {
    if game_clock.is_paused() {
        return;
    }

    let delta = time.delta_secs() * game_clock.speed.hack_multiplier();

    for site_state in multi_site.owned_sites.values_mut() {
        // Tick overload timer
        if site_state.hacker_overload_remaining_secs > 0.0 {
            site_state.hacker_overload_remaining_secs =
                (site_state.hacker_overload_remaining_secs - delta).max(0.0);

            // Agentic SOC auto-terminate
            if site_state.site_upgrades.has_agentic_soc
                && site_state.hacker_overload_remaining_secs > 0.0
                && (OVERLOAD_EFFECT_DURATION - site_state.hacker_overload_remaining_secs)
                    >= AGENTIC_SOC_TERMINATE_SECS
            {
                info!(
                    "Agentic SOC auto-terminated overload on site {:?}",
                    site_state.id
                );
                site_state.hacker_overload_remaining_secs = 0.0;
                detected_events.write(HackerDetectedEvent {
                    site_id: site_state.id,
                    attack_type: HackerAttackType::TransformerOverload,
                    auto_blocked: true,
                });
            }
        }

        // Tick price override timer
        let pricing = &mut site_state.service_strategy.pricing;
        if pricing.hacker_price_override.is_some() {
            pricing.hacker_price_override_remaining_secs =
                (pricing.hacker_price_override_remaining_secs - delta).max(0.0);

            // Agentic SOC auto-terminate
            if site_state.site_upgrades.has_agentic_soc
                && pricing.hacker_price_override_remaining_secs > 0.0
                && (PRICE_SLASH_EFFECT_DURATION - pricing.hacker_price_override_remaining_secs)
                    >= AGENTIC_SOC_TERMINATE_SECS
            {
                info!(
                    "Agentic SOC auto-terminated price slash on site {:?}",
                    site_state.id
                );
                pricing.hacker_price_override = None;
                pricing.hacker_price_override_remaining_secs = 0.0;
                detected_events.write(HackerDetectedEvent {
                    site_id: site_state.id,
                    attack_type: HackerAttackType::PriceSlash,
                    auto_blocked: true,
                });
            }

            // Natural expiry
            if pricing.hacker_price_override_remaining_secs <= 0.0 {
                pricing.hacker_price_override = None;
            }
        }
    }
}
