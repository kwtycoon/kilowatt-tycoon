//! Map, installation and accelerated fixture waves for headless stations.
use crate::{
    charger::ConnectorStandard,
    driver::{Model, PatienceLevel, VehicleType},
    grid::{ChargerPadType, SiteGrid, layout::SiteTemplateData, map::site_from_map},
    lifecycle::{DriverData, DriverSchedule},
    period::HZ,
    site::{CampaignLocation, SiteId},
};
use serde::{Deserialize, Serialize};
use std::{
    borrow::Cow,
    io::{self, Cursor},
    path::{Path, PathBuf},
};

pub type Unit = ((i32, i32), ChargerPadType);

/// Select the station assets once, at construction or restore. An explicit
/// path keeps the original directory API and never falls back to other data.
#[derive(Clone, Debug)]
pub enum Maps {
    /// The same TMX and TSX bytes on native and Wasm, with no runtime files.
    Bundled,
    /// Native filesystem directory or a logical path on Wasm.
    Directory(PathBuf),
}

impl<P: AsRef<Path>> From<P> for Maps {
    fn from(path: P) -> Self {
        Self::Directory(path.as_ref().to_owned())
    }
}

pub fn prepare(grid: &mut SiteGrid, units: &[Unit]) -> Result<(), String> {
    for &(pad, model) in units {
        grid.install_at_pad(pad, model)?;
    }
    if !grid.validate_for_open().can_open {
        return Err("station cannot open with this equipment".into());
    }
    Ok(())
}

// Tiled resolves external references against the referring file. Resolve
// "maps/../tilesets/..." lexically, without consulting a filesystem.
fn embedded(path: &Path) -> io::Result<&'static [u8]> {
    use std::path::Component;
    let mut parts = Vec::new();
    let missing = || {
        io::Error::new(
            io::ErrorKind::NotFound,
            format!("no embedded asset {}", path.display()),
        )
    };
    for component in path.components() {
        match component {
            Component::Normal(name) => parts.push(name.to_str().ok_or_else(missing)?),
            Component::CurDir => (),
            Component::ParentDir => {
                parts.pop().ok_or_else(missing)?;
            }
            _ => return Err(missing()),
        }
    }
    match parts.as_slice() {
        ["maps", "01_first_street.tmx"] => Ok(include_bytes!(
            "../../../../assets/maps/01_first_street.tmx"
        )),
        ["maps", "02_quick_charge_express.tmx"] => Ok(include_bytes!(
            "../../../../assets/maps/02_quick_charge_express.tmx"
        )),
        ["tilesets", "kilowatt_tiles.tsx"] => Ok(include_bytes!(
            "../../../../assets/tilesets/kilowatt_tiles.tsx"
        )),
        _ => Err(missing()),
    }
}

// A short CSV layer can cause an out-of-bounds access when
// site_from_map visits the last cells. Validate the declared shape before
// handing over the data, including on panic-abort Wasm builds.
fn check_csv_layers(bytes: &[u8]) -> io::Result<()> {
    use xml::reader::XmlEvent::*;
    let mut size = None;
    let mut csv = false;
    for event in xml::EventReader::new(bytes) {
        match event.map_err(io::Error::other)? {
            StartElement {
                name, attributes, ..
            } if name.local_name == "layer" => {
                let dimension = |key| {
                    attributes
                        .iter()
                        .find(|a| a.name.local_name == key)
                        .and_then(|a| a.value.parse::<usize>().ok())
                };
                size = dimension("width").and_then(|w| w.checked_mul(dimension("height")?));
            }
            StartElement {
                name, attributes, ..
            } if name.local_name == "data" => {
                csv = attributes
                    .iter()
                    .any(|a| a.name.local_name == "encoding" && a.value == "csv");
            }
            Characters(data) if csv => {
                if size != Some(data.split(',').count()) {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "wrong CSV tile count",
                    ));
                }
                csv = false;
            }
            EndElement { name } if csv && name.local_name == "data" => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "empty CSV layer",
                ));
            }
            _ => {}
        }
    }
    Ok(())
}

/// Fingerprint the exact bytes given to Tiled, including external tilesets.
/// Length framing separates resources. Machine-specific roots never enter
/// the revision, so a native host can relocate its maps directory.
#[derive(Default)]
struct MapReader {
    bundled: bool,
    revision: blake3::Hasher,
    files: Vec<PathBuf>,
}

impl tiled::ResourceReader for MapReader {
    type Resource = Cursor<Cow<'static, [u8]>>;
    type Error = io::Error;

    fn read_from(&mut self, path: &Path) -> io::Result<Self::Resource> {
        self.files.push(path.to_owned());
        let bytes = if cfg!(target_arch = "wasm32") || self.bundled {
            Cow::Borrowed(embedded(path)?)
        } else {
            Cow::Owned(std::fs::read(path)?)
        };
        if path.extension().is_some_and(|ext| ext == "tmx") {
            check_csv_layers(&bytes)?;
        }
        self.revision.update(&(bytes.len() as u64).to_le_bytes());
        self.revision.update(&bytes);
        Ok(Cursor::new(bytes))
    }
}

pub fn load_grid(
    file: &Path,
    transformer: Option<(i32, i32)>,
) -> Result<(SiteTemplateData, SiteGrid), String> {
    read_grid(file, transformer, MapReader::default()).map(|(template, grid, _)| (template, grid))
}

// Validate before site_from_map iterates the declared area or converts
// floating-point Tiled zones to integer grid coordinates.
fn check_geometry(map: &tiled::Map) -> Result<(), String> {
    let file = map.source.display();
    if map.tile_width == 0 || map.tile_height == 0 || map.width == 0 || map.height == 0 {
        return Err(format!("{file}: empty map or tile dimensions"));
    }
    let mut terrain = false;
    for layer in map.layers() {
        match layer.layer_type() {
            tiled::LayerType::Tiles(t) if layer.name == "tiles" => {
                terrain = t.width() == Some(map.width) && t.height() == Some(map.height);
            }
            tiled::LayerType::Objects(zones) if layer.name == "zones" => {
                for z in zones.objects() {
                    if let tiled::ObjectShape::Rect { width, height } = z.shape
                        && ![z.x, z.y, width, height].iter().all(|v| v.is_finite())
                    {
                        return Err(format!("{file}: invalid {} zone", z.user_type));
                    }
                }
            }
            _ => {}
        }
    }
    if !terrain || map.tilesets().is_empty() {
        return Err(format!("{file}: missing or mismatched terrain"));
    }
    for set in map.tilesets() {
        if set.tilecount == 0 || set.tile_width == 0 || set.tile_height == 0 {
            return Err(format!(
                "{file}: empty tileset or tile dimensions in {}",
                set.source.display()
            ));
        }
    }
    Ok(())
}

fn read_grid(
    file: &Path,
    transformer: Option<(i32, i32)>,
    reader: MapReader,
) -> Result<(SiteTemplateData, SiteGrid, [u8; 32]), String> {
    let mut loader = tiled::Loader::with_reader(reader);
    let map = loader.load_tmx_map(file).map_err(|e| {
        // XML errors from an external TSX do not include its name.
        let files = loader
            .reader()
            .files
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>();
        format!("{}: {e}", files.join(", "))
    })?;
    check_geometry(&map)?;
    let (template, mut grid) = site_from_map(&map)
        .ok_or_else(|| format!("{}: station map requires an entry and exit", file.display()))?;
    for (x, y) in [grid.entry_pos, grid.exit_pos] {
        if !grid.is_valid(x, y) {
            return Err(format!(
                "{}: gate outside station at ({x}, {y})",
                file.display()
            ));
        }
    }
    if let Some((x, y)) = transformer {
        grid.place_transformer(x, y, 500.)
            .map_err(|e| format!("{}: {e}", file.display()))?;
    }
    Ok((
        template,
        grid,
        *loader.reader().revision.finalize().as_bytes(),
    ))
}

pub struct Plan {
    pub template: SiteTemplateData,
    pub grid: SiteGrid,
    pub capacity: f32,
    pub units: Vec<Unit>,
    pub revision: [u8; 32],
}

// Keep the runtime smoke test and the list of possible layouts inseparable.
macro_rules! layouts {
    ($($(#[$attr:meta])* $name:ident),+ $(,)?) => {
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        pub enum Layout { $($(#[$attr])* $name),+ }

        impl Layout {
            pub const ALL: &'static [Self] = &[$(Self::$name),+];
        }
    }
}

layouts! {
    Express,
    Edison,
    FirstStreet,
    /// Fully equipped First Street for sustained network traffic.
    EightBay,
}

impl CampaignLocation {
    /// Installed presets for this property. Campaign-only locations have none.
    pub fn layouts(self) -> impl Iterator<Item = Layout> {
        Layout::ALL
            .iter()
            .copied()
            .filter(move |layout| layout.location() == self)
    }
}

impl Layout {
    pub const fn location(self) -> CampaignLocation {
        match self {
            Self::FirstStreet | Self::EightBay => CampaignLocation::FirstStreetStation,
            Self::Express | Self::Edison => CampaignLocation::QuickChargeExpress,
        }
    }

    pub fn parking_lot(self) -> bool {
        self.location() == CampaignLocation::FirstStreetStation
    }

    pub(super) fn source(self) -> (&'static str, (i32, i32)) {
        let file = self.location().map_file();
        (file, if self.parking_lot() { (13, 1) } else { (14, 1) })
    }

    /// Load and validate all equipment on the station grid.
    pub fn installed(self, maps: impl Into<Maps>) -> Result<Plan, String> {
        let mut plan = self.load(maps)?;
        prepare(&mut plan.grid, &plan.units).map_err(|e| format!("{}: {e}", self.source().0))?;
        Ok(plan)
    }

    pub fn load(self, maps: impl Into<Maps>) -> Result<Plan, String> {
        use ChargerPadType::*;
        let (file, pad) = self.source();
        let mut reader = MapReader::default();
        let root = match maps.into() {
            Maps::Bundled => {
                reader.bundled = true;
                PathBuf::from("maps")
            }
            Maps::Directory(path) => path,
        };
        let (template, grid, assets) = read_grid(&root.join(file), Some(pad), reader)?;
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
        // Two layouts can share a TMX while installing different hardware.
        let mut revision = blake3::Hasher::new();
        revision.update(&assets);
        revision.update(&capacity.to_le_bytes());
        revision.update(&pad.0.to_le_bytes());
        revision.update(&pad.1.to_le_bytes());
        for &((x, y), model) in &units {
            revision.update(&x.to_le_bytes());
            revision.update(&y.to_le_bytes());
            revision.update(format!("{model:?}\0").as_bytes());
        }
        Ok(Plan {
            template,
            grid,
            capacity,
            units,
            revision: *revision.finalize().as_bytes(),
        })
    }

    /// The accelerated test profile only. Normal service uses generated demand.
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
            max_charge_kw: None,
            id: format!("visit-{n:05}"),
            // A physical test vehicle can change cabinets. Its token stays
            // stable and cannot collide with another site's concurrent arrival.
            evcc_id: Some(format!("{:04X}{:08X}", site.0, n + 1)),
            vehicle,
            inlet: Some(inlet),
            vehicle_name: Model::typical(vehicle).name.into(),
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
            // Low enough to draw the cabinet's full rating throughout.
            arrival_soc: Some(0.2),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advertised_layouts_install_on_their_actual_campaign_maps() {
        let mut layouts = Vec::new();
        for &location in CampaignLocation::ALL {
            for layout in location.layouts() {
                let plan = layout.installed(Maps::Bundled).unwrap();
                assert_eq!(plan.template.name, location.name());
                assert_eq!(layout.location(), location);
                layouts.push(layout);
            }
        }
        assert_eq!(layouts.len(), Layout::ALL.len());
        assert!(Layout::ALL.iter().all(|layout| layouts.contains(layout)));
    }

    #[test]
    fn embedded_references_are_relative_to_the_asset_root() {
        let asset = |name: &str| embedded(Path::new(name));
        assert_eq!(
            asset("maps/../tilesets/./kilowatt_tiles.tsx").unwrap(),
            asset("tilesets/kilowatt_tiles.tsx").unwrap()
        );
        for path in [
            "maps/kilowatt_tiles.tsx",
            "elsewhere/01_first_street.tmx",
            "../maps/01_first_street.tmx",
            "/maps/01_first_street.tmx",
        ] {
            let err = asset(path).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::NotFound);
            assert!(err.to_string().contains(path));
        }
    }
}
