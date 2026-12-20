//! Translate equipment command outcomes into campaign messages and rewards.

use bevy::prelude::*;
use rand::Rng;

use crate::components::charger::{Charger, RemoteAction};
use crate::errors::{ChargeOpsError, ChargeOpsResult};
use crate::events::{ChargerFaultResolvedEvent, RemoteActionRequestEvent, RemoteActionResultEvent};

/// Result of executing a remote action
#[derive(Debug, Clone)]
pub struct ActionExecutionResult {
    pub success: bool,
    pub fault_resolved: bool,
    pub message: String,
}

/// Try to execute a remote action on a charger.
///
/// This is a fallible helper function that can be used for testing
/// or for more granular error handling.
pub fn try_execute_action<O>(
    charger: &mut kwt_engine::charger::Charger<O>,
    action: RemoteAction,
    success_roll: f32,
) -> ChargeOpsResult<ActionExecutionResult> {
    use kwt_engine::faults::RemoteResult::*;
    let result = charger.remote_action(action, success_roll);
    let message = match result {
        Offline => "No connection to the charger. Try again when it is back online.".into(),
        ServiceHold => "On-site service hold. Only the lock owner can release this circuit.".into(),
        Trapped => "Connector stuck in vehicle. Send your hero or a technician.".into(),
        CoolingDown => {
            return Err(ChargeOpsError::ActionFailed {
                action: format!("{action:?}"),
                reason: "Action is on cooldown".into(),
            });
        }
        Failed { rate } => format!(
            "{action:?} failed (rolled {:.0}%, needed < {:.0}%)",
            success_roll * 100.,
            rate * 100.
        ),
        NeedsTechnician(fault) => {
            format!("{action:?} succeeded but fault {fault:?} requires technician")
        }
        Cleared => format!("{action:?} succeeded, fault cleared"),
        Healthy => format!("{action:?} succeeded, no fault to clear"),
        NoJam => "No jammed connector to release".into(),
        Disabled => format!("Charger {} disabled", charger.id),
        Enabled => format!("Charger {} enabled", charger.id),
    };
    Ok(ActionExecutionResult {
        success: !matches!(result, Offline | ServiceHold | Trapped | Failed { .. }),
        fault_resolved: result == Cleared,
        message,
    })
}

/// Process remote action requests (always available, not gated on O&M tier)
pub fn action_system(
    mut action_events: MessageReader<RemoteActionRequestEvent>,
    mut chargers: Query<(&mut Charger, &crate::components::BelongsToSite)>,
    mut result_events: MessageWriter<RemoteActionResultEvent>,
    mut resolved_events: MessageWriter<ChargerFaultResolvedEvent>,
    game_clock: Res<crate::resources::GameClock>,
    multi_site: Res<crate::resources::MultiSiteManager>,
    mut game_state: ResMut<crate::resources::GameState>,
) {
    let mut rng = rand::rng();

    for event in action_events.read() {
        // Try to get the charger - log warning and continue if not found
        let Ok((mut charger, belongs)) = chargers.get_mut(event.charger_entity) else {
            warn!(
                "Action {:?} requested for non-existent entity {:?}",
                event.action, event.charger_entity
            );
            continue;
        };

        let charger_id = charger.id.clone();
        let success_roll = rng.random::<f32>();

        // Execute the action using the fallible helper
        match try_execute_action(&mut charger, event.action, success_roll) {
            Ok(execution_result) => {
                info!("{}: {}", charger_id, execution_result.message);

                // Send fault resolved event if applicable
                if execution_result.fault_resolved {
                    let oem_recovery = multi_site
                        .get_site(belongs.site_id)
                        .map(|s| s.site_upgrades.oem_tier.reliability_recovery_multiplier())
                        .unwrap_or(1.0);
                    charger.finish_reboot(game_clock.total_game_time, oem_recovery);

                    game_state.record_reputation(crate::resources::ReputationSource::Repair);

                    resolved_events.write(ChargerFaultResolvedEvent {
                        charger_entity: event.charger_entity,
                        charger_id: charger_id.clone(),
                    });
                }

                // Send result event
                result_events.write(RemoteActionResultEvent {
                    charger_entity: event.charger_entity,
                    charger_id,
                    action: event.action,
                    success: execution_result.success,
                });
            }
            Err(e) => {
                // Action couldn't be executed (e.g., on cooldown)
                info!("Action {:?} on {}: {}", event.action, charger_id, e);

                // Still send a failure result event
                result_events.write(RemoteActionResultEvent {
                    charger_entity: event.charger_entity,
                    charger_id,
                    action: event.action,
                    success: false,
                });
            }
        }
    }
}
