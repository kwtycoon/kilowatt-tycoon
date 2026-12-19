use crate::resources::GameState;

/// Both inspectors use the same equipment account and resale rule.
pub(crate) fn toggle_cable_protection<O>(
    charger: &mut kwt_engine::charger::Charger<O>,
    game: &mut GameState,
) -> bool {
    let price = charger.anti_theft_cable_price();
    if charger.anti_theft_cable {
        game.refund_build(price);
    } else if !game.try_spend_build(price) {
        return false;
    }
    charger.anti_theft_cable = !charger.anti_theft_cable;
    true
}
