use super::{SiteEnergyConfig, TouPeriod};

impl SiteEnergyConfig {
    /// Split the average metered energy when one Fast frame straddles
    /// a tariff change. No time slicing of the equipment state is needed.
    pub(crate) fn tariff_parts(&self, end: f32, seconds: f32) -> [(TouPeriod, f32); 2] {
        let start = end - seconds;
        let overlap = |a: f32, b: f32| {
            (end.min(b * self.day_length_game_seconds)
                - start.max(a * self.day_length_game_seconds))
            .clamp(0., seconds)
        };
        let on = match (self.current_tou_period(start), self.current_tou_period(end)) {
            (TouPeriod::OnPeak, TouPeriod::OnPeak) => seconds,
            _ if self.on_peak_end < self.on_peak_start => {
                seconds - overlap(self.on_peak_end, self.on_peak_start)
            }
            _ => overlap(self.on_peak_start, self.on_peak_end),
        };
        [(TouPeriod::OffPeak, seconds - on), (TouPeriod::OnPeak, on)]
    }

    pub fn hours_to_transition(&self, time: f32) -> f32 {
        let day = self.day_length_game_seconds;
        if self.on_peak_start == self.on_peak_end {
            return day / 3600.;
        }
        let edge = match self.current_tou_period(time) {
            TouPeriod::OffPeak => self.on_peak_start,
            TouPeriod::OnPeak => self.on_peak_end,
        } * day;
        (edge - time).rem_euclid(day) / 3600.
    }
}
