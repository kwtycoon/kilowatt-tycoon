//! Quoting and installing a configured charger.
use crate::resources::{BuildTool, ChargerPadType};
use serde::{Deserialize, Serialize};

pub const GUIDE_PRICE: f32 = 85.;

/// Only these factory configurations are sold. Both leads share one meter.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Wiring {
    #[default]
    Original,
    Nacs,
    Mixed,
}

impl Wiring {
    fn original(&self) -> bool {
        *self == Self::Original
    }

    pub fn choices(tool: BuildTool) -> &'static [Self] {
        use BuildTool::*;
        match tool {
            ChargerL2 | ChargerDCFC100 => &[Self::Original, Self::Nacs],
            ChargerDCFC150 | ChargerDCFC350 => &[Self::Original, Self::Mixed, Self::Nacs],
            _ => &[Self::Original],
        }
    }

    pub fn label(self, tool: BuildTool) -> &'static str {
        match self {
            Self::Original if tool == BuildTool::ChargerL2 => "J1772",
            Self::Original if tool == BuildTool::ChargerMCS1000 => "MCS",
            Self::Original => "CCS1",
            Self::Mixed => "CCS1 + NACS",
            Self::Nacs => "NACS",
        }
    }

    pub fn configure(self, base: ChargerPadType) -> ChargerPadType {
        use ChargerPadType::*;
        match (base.cabinet(), self) {
            (L2, Self::Nacs) => L2Nacs,
            (DCFC100, Self::Nacs) => DCFC100Nacs,
            (DCFC150, Self::Nacs) => DCFC150Nacs,
            (DCFC350, Self::Nacs) => DCFC350Nacs,
            (DCFC150, Self::Mixed) => DCFC150Mixed,
            (DCFC350, Self::Mixed) => DCFC350Mixed,
            (other, _) => other,
        }
    }
}

/// Selection for the next purchase. Each placement copies its own kit so
/// changing the toolbar cannot recolour equipment awaiting entity creation.
#[derive(
    bevy::prelude::Resource, Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize,
)]
pub struct Kit {
    #[serde(default, skip_serializing_if = "Wiring::original")]
    pub wiring: Wiring,
    pub finish: u8,
    pub swivel: bool,
}

impl Kit {
    pub fn wiring_price(self, tool: BuildTool) -> i32 {
        let Some(model) = tool.charger_model() else {
            return 0;
        };
        let leads = self.wiring.configure(model).lead_set();
        let nacs = (0..leads.count())
            .filter(|&i| leads.standard(i) == crate::components::ConnectorStandard::Nacs)
            .count() as i32;
        nacs * if model.is_dcfc() { 750 } else { 125 }
    }

    pub fn price(self, tool: BuildTool) -> i32 {
        let count = tool.charger_model().map_or(0, |m| m.lead_set().count()) as i32;
        tool.cost()
            + self.wiring_price(tool)
            + if self.swivel {
                count * GUIDE_PRICE as i32
            } else {
                0
            }
    }

    pub fn install<O>(self, c: &mut kwt_engine::charger::Charger<O>) {
        c.connectors.finish = if self.finish <= 2 { self.finish } else { 0 };
        let count = c.lead_count();
        c.connectors.reinforced_guide = std::array::from_fn(|i| self.swivel && i < count);
    }
}

/// Consumed exactly once by the scene sync, keyed within the owning site.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Purchase {
    pub pad: (i32, i32),
    pub model: ChargerPadType,
    pub kit: Kit,
}
