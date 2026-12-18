//! Reserve gross AC input on the physical path before dispatching onsite
//! generation. Public sessions have first claim, then the service load bank.
use super::{Branch, SupplyLimit};
pub struct Capacity {
    columns: usize,
    main: [f32; 3],
    rows: Vec<[f32; 3]>,
    shutdown: bool,
    dc: f32,
    dc_limit: SupplyLimit,
}

impl Capacity {
    pub fn new(
        columns: usize,
        main_kva: f32,
        rows: impl Iterator<Item = f32>,
        dc: f32,
        throttle: f32,
    ) -> Self {
        let shutdown = !throttle.is_finite() || throttle <= 0.;
        let dc_limit = if !dc.is_finite() || dc <= 0. {
            SupplyLimit::NoTransformer
        } else if throttle < 1. {
            SupplyLimit::Thermal
        } else {
            SupplyLimit::Transformer
        };
        Self {
            shutdown: shutdown || main_kva <= 0.,
            columns,
            main: [if shutdown { 0. } else { main_kva }; 3],
            rows: rows.map(|r| [r; 3]).collect(),
            dc: if dc.is_finite() {
                dc.max(0.) * throttle.clamp(0., 1.)
            } else {
                0.
            },
            dc_limit,
        }
    }

    /// Allocate the peak during a pulse. Metering converts back to a step
    /// average only after all independent constraints have been applied.
    pub(super) fn reserve(
        &mut self,
        branch: Branch,
        index: usize,
        input_kva: f32,
    ) -> (f32, SupplyLimit) {
        let mut row = self.rows.get_mut(index / self.columns);
        if self.shutdown || branch.input_amps == 0 || !input_kva.is_finite() {
            return (0., SupplyLimit::Shutdown);
        }
        let mut allocated = input_kva;
        let mut binding = SupplyLimit::None;
        let mut cap = |max: f32, reason| {
            if allocated > max {
                allocated = max.max(0.);
                binding = reason;
            }
        };
        cap(branch.input_kva(), SupplyLimit::Cabinet);
        let legs = branch.phases(1.);
        let main_limit = if self.main[0] == self.main[1] && self.main[1] == self.main[2] {
            SupplyLimit::Main
        } else {
            SupplyLimit::Phase
        };
        for (i, factor) in legs.into_iter().enumerate() {
            if factor > 0. {
                cap(self.main[i] / factor, main_limit);
                if let Some(ref r) = row {
                    cap(r[i] / factor, SupplyLimit::Row);
                }
            }
        }
        if branch.phase.is_none() {
            cap(self.dc, self.dc_limit);
            self.dc = (self.dc - allocated).max(0.);
        }
        for (i, used) in branch.phases(allocated).into_iter().enumerate() {
            self.main[i] = (self.main[i] - used).max(0.);
            if let Some(r) = row.as_deref_mut() {
                r[i] = (r[i] - used).max(0.);
            }
        }
        (allocated, binding)
    }
}
