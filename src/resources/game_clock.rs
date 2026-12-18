//! The campaign persists the marina's water state alongside its clock.
pub(crate) use kwt_engine::clock::LEDGER_EPOCH;
pub use kwt_engine::clock::{DAY_LENGTH_SECONDS, GameSpeed};
pub type GameClock = kwt_engine::clock::GameClock<super::marina::Lake>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ledger_days_stay_distinct_across_short_months_and_year_end() {
        let mut clock = GameClock::default();
        let mut game = crate::resources::GameState::default();
        assert_eq!(game.ledger.current_date, clock.ledger_date());
        for _ in 0..360 {
            let date = clock.ledger_date();
            assert_eq!(
                GameClock::ledger_date_label(date),
                format!("{:02}/{:02}", clock.month, clock.day)
            );
            game.ledger.current_date = date;
            game.add_charging_revenue(2.);
            assert_eq!(game.ledger.daily_totals(date).charging_revenue, 2.);
            clock.start_new_day();
            assert_eq!(date.succ_opt(), Some(clock.ledger_date()));
        }
        assert_eq!((clock.year, clock.month, clock.day), (2, 1, 1));
        assert_eq!(GameClock::ledger_date_label(clock.ledger_date()), "01/01");
        assert_eq!(
            game.ledger
                .daily_totals(clock.ledger_date())
                .charging_revenue,
            0.
        );
    }
}
