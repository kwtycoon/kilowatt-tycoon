//! Install the shared site-local index for chargers with campaign service history.
use crate::resources::CharacterKind;
use bevy::ecs::{lifecycle::HookContext, world::DeferredWorld};
pub use kwt_engine::lifecycle::ChargerIndex;
pub fn on_charger_added(world: DeferredWorld, context: HookContext) {
    kwt_engine::lifecycle::on_charger_added::<CharacterKind>(world, context)
}
pub fn on_charger_removed(world: DeferredWorld, context: HookContext) {
    kwt_engine::lifecycle::on_charger_removed::<CharacterKind>(world, context)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hooks::HooksPlugin;
    use crate::{
        components::{BelongsToSite, Charger},
        resources::SiteId,
    };
    use bevy::prelude::*;

    fn add_charger(app: &mut App, site: SiteId) -> Entity {
        app.world_mut()
            .spawn((
                Charger {
                    id: "chg_01".into(),
                    grid_position: Some((5, 10)),
                    ..default()
                },
                BelongsToSite::new(site),
            ))
            .id()
    }

    #[test]
    fn identical_charger_keys_are_scoped_to_their_owner() {
        let mut app = App::new();
        app.add_plugins(HooksPlugin);
        let a = SiteId(1);
        let b = SiteId(2);
        let first = add_charger(&mut app, a);
        let second = add_charger(&mut app, b);

        let index = app.world().resource::<ChargerIndex>();
        assert_eq!(index.count(), 2);
        assert_eq!(index.get_by_id(a, "chg_01"), Some(first));
        assert_eq!(index.get_by_position(a, 5, 10), Some(first));
        assert_eq!(index.get_by_id(b, "chg_01"), Some(second));
        assert_eq!(index.get_by_position(b, 5, 10), Some(second));

        app.world_mut().despawn(first);
        let index = app.world().resource::<ChargerIndex>();
        assert!(!index.contains_id(a, "chg_01"));
        assert!(!index.contains_position(a, 5, 10));
        assert_eq!(index.get_by_id(b, "chg_01"), Some(second));
        assert_eq!(index.get_by_position(b, 5, 10), Some(second));
        assert_eq!(index.all_entities().collect::<Vec<_>>(), [second]);
    }

    #[test]
    fn removing_an_old_entity_preserves_replacement_keys() {
        let mut app = App::new();
        app.add_plugins(HooksPlugin);
        let site = SiteId(3);
        let old = add_charger(&mut app, site);
        let replacement = add_charger(&mut app, site);
        app.world_mut().entity_mut(old).remove::<Charger>();
        let index = app.world().resource::<ChargerIndex>();
        assert_eq!(index.get_by_id(site, "chg_01"), Some(replacement));
        assert_eq!(index.get_by_position(site, 5, 10), Some(replacement));
        app.world_mut().despawn(replacement);
        assert_eq!(app.world().resource::<ChargerIndex>().count(), 0);
    }
}
