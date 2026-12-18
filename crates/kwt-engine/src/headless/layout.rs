//! Map, installation and fixed arrival waves shared by the network and standalone stations.
use crate::{
    charger::ConnectorStandard,
    driver::{PatienceLevel, VehicleType},
    grid::{ChargerPadType, SiteGrid, layout::SiteTemplateData, map::site_from_map},
    lifecycle::{DriverData, DriverSchedule},
    period::HZ,
    site::SiteId,
};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub type Unit = ((i32, i32), ChargerPadType);

pub fn prepare(grid: &mut SiteGrid, units: &[Unit]) -> Result<(), String> {
    for &(pad, model) in units {
        grid.install_at_pad(pad, model)?;
    }
    if !grid.validate_for_open().can_open {
        return Err("station cannot open with this equipment".into());
    }
    Ok(())
}

pub fn load_grid(
    file: &Path,
    transformer: Option<(i32, i32)>,
) -> Result<(SiteTemplateData, SiteGrid), String> {
    let map = tiled::Loader::new()
        .load_tmx_map(file)
        .map_err(|e| format!("{}: {e}", file.display()))?;
    let (template, mut grid) =
        site_from_map(&map).ok_or("station map requires an entry and exit")?;
    if let Some((x, y)) = transformer {
        grid.place_transformer(x, y, 500.)?;
    }
    Ok((template, grid))
}

pub struct Plan {
    pub template: SiteTemplateData,
    pub grid: SiteGrid,
    pub capacity: f32,
    pub units: Vec<Unit>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Layout {
    Express,
    Edison,
    FirstStreet,
    /// Fully equipped First Street for sustained native network traffic.
    EightBay,
}

impl Layout {
    pub fn parking_lot(self) -> bool {
        matches!(self, Self::FirstStreet | Self::EightBay)
    }
    pub fn load(self, maps: impl AsRef<Path>) -> Result<Plan, String> {
        use ChargerPadType::*;
        let (file, pad) = if self.parking_lot() {
            ("01_first_street.tmx", (13, 1))
        } else {
            ("02_quick_charge_express.tmx", (14, 1))
        };
        let (template, grid) = load_grid(&maps.as_ref().join(file), Some(pad))?;
        let mut capacity = template.grid_capacity_kva;
        let units = match self {
            Layout::Express => vec![((2, 1), DCFC150), ((4, 1), DCFC150)],
            Layout::Edison => {
                capacity = 180.;
                vec![((2, 1), DCFC150Mixed), ((4, 1), DCFC150Nacs)]
            }
            Layout::EightBay => {
                let mut pads: Vec<_> = grid
                    .get_parking_bays()
                    .into_iter()
                    .map(|(x, y)| {
                        let (dx, dy) = grid
                            .get_content(x, y)
                            .charger_offset()
                            .ok_or("bay without pad")?;
                        Ok(((x + dx, y + dy), DCFC50))
                    })
                    .collect::<Result<Vec<_>, &str>>()?;
                pads.sort_by_key(|(pad, _)| *pad);
                if pads.len() != 8 {
                    return Err("expected eight bays".into());
                }
                capacity = 500.;
                pads
            }
            Layout::FirstStreet => {
                capacity = 60.;
                let third = grid
                    .get_parking_bays()
                    .into_iter()
                    .filter_map(|(x, y)| {
                        let (dx, dy) = grid.get_content(x, y).charger_offset()?;
                        Some((x + dx, y + dy))
                    })
                    .filter(|p| ![(4, 5), (8, 9)].contains(p))
                    .min()
                    .ok_or("missing third parking bay")?;
                vec![((4, 5), L2), ((8, 9), L2Nacs), (third, L2)]
            }
        };
        Ok(Plan {
            template,
            grid,
            capacity,
            units,
        })
    }

    pub fn script(self, site: SiteId, schedule: &mut DriverSchedule, tick: u64) {
        let layout = self;
        // Stagger heavy waves at tick precision across sites, never by skipping
        // physics. Each physical bay has a distinct customer in each wave.
        let (cycle, count, spacing, offset) = match layout {
            Layout::Express => (90 * HZ, 4, HZ, 0),
            Layout::EightBay => (
                300 * HZ,
                8,
                2 * HZ,
                u64::from(site.0).saturating_sub(1) % (2 * HZ),
            ),
            Layout::Edison | Layout::FirstStreet => (300 * HZ, 2, HZ, 0),
        };
        let Some(tick) = tick.checked_sub(offset) else {
            return;
        };
        let local = tick % cycle;
        let i = local / spacing;
        if !local.is_multiple_of(spacing) || i >= count {
            return;
        }
        let n = tick / cycle * count + i;
        let inlet = if matches!(layout, Layout::Edison | Layout::FirstStreet) && i == 1 {
            ConnectorStandard::Nacs
        } else {
            ConnectorStandard::Ccs1
        };
        let vehicle = if i.is_multiple_of(2) {
            VehicleType::Suv
        } else {
            VehicleType::Sedan
        };
        schedule.drivers.push(DriverData {
            id: format!("visit-{n:05}"),
            // A physical test vehicle can change cabinets. Its token stays
            // stable and cannot collide with another site's concurrent arrival.
            evcc_id: Some(format!("{:04X}{:08X}", site.0, n + 1)),
            vehicle,
            inlet: Some(inlet),
            vehicle_name: format!("{vehicle:?}"),
            arrival_time: 0.,
            target_charger: Some(format!(
                "chg_{:02}",
                if layout == Layout::EightBay {
                    i + 1
                } else {
                    i % 2 + 1
                }
            )),
            patience: PatienceLevel::High,
            charge_needed_kwh: match layout {
                Layout::Express => 0.35,
                Layout::Edison => 5.,
                Layout::FirstStreet => 0.5,
                Layout::EightBay => 1.5,
            },
            notes: String::new(),
        });
    }
}
