//! Consume the regular orders UI. All movement, assignments and service
//! progress on this path come back through the confirmed station reading.
use super::*;
use kilowatt_tycoon::network::{self, Cabinet, Displayed, Order as Request};

fn request(target: Target, site: &network::Site, units: &Query<&Cabinet>) -> Option<Request> {
    let outlet = |entity| units.get(entity).ok().map(|c| c.0);
    Some(match target {
        Target::Point(point) => Request::Move { point },
        Target::Locker => Request::Restock,
        Target::Park(id) => Request::Cart {
            outlet: outlet(id)?,
        },
        Target::Unit(id, None) => {
            let outlet = outlet(id)?;
            let unit = site.outlets.get(outlet)?;
            if unit.jammed {
                // A free release is still a repair of one occurrence. An
                // unqualified guard order could reach the next customer.
                if !unit.active_fault.is_some_and(FaultType::is_rescue) {
                    return None;
                }
                Request::Repair {
                    outlet,
                    incident: (*site.incidents.get(outlet)?)?,
                    price: 0.,
                }
            } else {
                Request::Guard { outlet }
            }
        }
        Target::Unit(id, Some(quote)) if quote.restarts() => Request::Restart {
            outlet: outlet(id)?,
        },
        Target::Unit(id, Some(quote)) => {
            let outlet = outlet(id)?;
            Request::Repair {
                outlet,
                incident: (*site.incidents.get(outlet)?)?,
                price: quote.price,
            }
        }
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn project(
    mut station_input: kilowatt_tycoon::ui::StationInput,
    display: Option<Res<Displayed>>,
    scene: Res<Scene>,
    sites: Res<MultiSiteManager>,
    mut patrol: ResMut<Patrol>,
    mut map: ResMut<MapCache>,
    mut hosts: Query<(&Host, &mut Transform, &mut Action)>,
    units: Query<&Cabinet>,
    cabinets: Query<(Entity, &Charger)>,
    mode: Res<ViewMode>,
    orbit: Single<&Orbit>,
    time: Res<Time>,
    mut last_stride: Local<Option<(u64, u32, u64)>>,
) {
    let (Some(display), Some(site)) = (display, sites.active_site()) else {
        return;
    };
    let s = &display.0;
    if s.id != site.id.0 || scene.site != Some(site.id) {
        return;
    }
    let hero = &s.property.hero;
    if patrol.site != Some(site.id) || patrol.layout_revision != site.grid.revision {
        *patrol = Patrol {
            site: Some(site.id),
            layout_revision: site.grid.revision,
            ..default()
        };
    }
    if let Some((text, left)) = patrol.notice {
        let remaining = left - time.delta_secs();
        patrol.notice = (remaining > 0.).then_some((text, remaining));
    }
    let floor = map.surface(&scene, site);
    let position = vec3(
        hero.position.x,
        floor.height(hero.position),
        hero.position.y,
    );
    let Some(session) = station_input.session() else {
        return;
    };
    let input = if let Some(interruption) = patrol.interruption.take() {
        Some(interruption)
    } else if let Some(next) = patrol.next.take() {
        request(next, s, &units)
    } else if let Some(stride) = mode.nav.frame.stride
        && !mode.follow.enabled
        && mode.photo.is_none()
        && !mode.local_menu
        && session.can_operate()
        && !matches!(
            hero.assignment.activity,
            HeroActivity::Repairing | HeroActivity::Preparing
        )
        && *last_stride != Some((session.generation(), s.id, s.tick))
    {
        let (direction, gait) = stride.step(position, &orbit, 1. / kwt_server::HZ as f32);
        // A hold in the camera's neutral zone is not a move. Leave the
        // current job alone and let a drag out of it use this same tick.
        direction.try_normalize().map(|direction| {
            *last_stride = Some((session.generation(), s.id, s.tick));
            Request::Stride {
                direction,
                run: gait == Action::Run,
            }
        })
    } else {
        None
    };
    if let Some(order) = input
        && let Err(message) = station_input.act(site.id, network::Action::Hero { order })
    {
        patrol.notify(message);
    }

    // Leave camera choices and local selection alone on each tab.
    patrol.away = hero.position.distance(entrance(&scene, site).xz()) > 0.01;
    patrol.freeing_plug = hero.assignment.releasing_connector();
    patrol.service_gear = hero.assignment.activity == HeroActivity::Repairing;
    patrol.trip = hero.destination.map(|goal| {
        let target = if hero.restocking() {
            Target::Locker
        } else if let Some((id, _)) = cabinets.iter().find(|(_, c)| c.grid_position == hero.pad) {
            if hero.pushing {
                Target::Park(id)
            } else {
                Target::Unit(id, None)
            }
        } else {
            Target::Point(goal)
        };
        Trip {
            target,
            goal,
            haul: None,
            facing: None,
            travel: walk::Travel::new(walk::Travel::REPAIR),
            route: hero.route().to_vec(),
            refresh: 0.,
            revision: site.grid.revision,
        }
    });
    for (host, mut pose, mut action) in &mut hosts {
        if host.site != site.id {
            continue;
        }
        pose.translation = position;
        pose.rotation = Quat::from_rotation_y(hero.yaw);
        *action = if hero.pushing {
            Action::Push
        } else if hero.moving() {
            if hero.running {
                Action::Run
            } else {
                Action::Walk
            }
        } else {
            match hero.assignment.activity {
                HeroActivity::Idle => Action::Idle,
                HeroActivity::Repairing => Action::Repair,
                HeroActivity::Guarding => Action::Guard,
                _ => Action::Observe,
            }
        };
    }
}
