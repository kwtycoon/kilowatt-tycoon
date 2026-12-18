//! Private pipe to the local adapter. Only the host owns this descriptor.
//! Each reply represents one completed network boundary.
use kilowatt_tycoon::{resources::SiteGrid, systems::headless::*};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::io::{self, BufRead};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch {
    watch: Option<BTreeSet<u32>>,
    from: u64,
    to: u64,
    commands: Vec<Value>,
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Start {
    // The original adapter sends an array and receives all sites.
    All(Vec<Config>),
    Selected {
        sites: Vec<Config>,
        watch: BTreeSet<u32>,
    },
    Scale {
        eight_bay_sites: u32,
        watch: BTreeSet<u32>,
    },
}

fn maps(network: &Network, watch: Option<&BTreeSet<u32>>) -> Result<Vec<Value>, &'static str> {
    if watch.is_some_and(|ids| ids.iter().any(|id| !network.sites.contains_key(id))) {
        return Err("unknown watched site");
    }
    let mut maps = vec![];
    for (&id, s) in &network.sites {
        if watch.is_some_and(|ids| !ids.contains(&id)) {
            continue;
        }
        let grid = &s.site().grid;
        let mut cells = vec![];
        for y in 0..grid.height {
            for x in 0..grid.width {
                let tile = grid.get_content(x, y);
                let surface = if tile.is_parking() {
                    "bay"
                } else if tile.is_public_road() {
                    "road"
                } else if tile.is_driveable() {
                    "lot"
                } else {
                    "land"
                };
                cells.push(json!([x, y, surface, format!("{tile:?}")]));
            }
        }
        maps.push(json!({"width":grid.width,"height":grid.height,"cells":cells,"origin":SiteGrid::grid_to_world(0,0).to_array(),
            "tile":kilowatt_tycoon::resources::TILE_SIZE,"entry":grid.entry_pos,"exit":grid.exit_pos}));
    }

    Ok(maps)
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut lines = io::stdin().lock().lines();
    let initial = lines.next().ok_or("missing configuration")??;
    let (configs, mut watch) = match serde_json::from_str::<Start>(&initial)? {
        Start::All(sites) => (sites, None),
        Start::Selected { sites, watch } => (sites, Some(watch)),
        Start::Scale {
            eight_bay_sites,
            watch,
        } => (crate::scale::sites(eight_bay_sites)?, Some(watch)),
    };
    let mut network = Network::new(configs)?;
    let mut meta = json!({"version":4,"hz":HZ,"maps":maps(&network,watch.as_ref())?});
    if let Some(ids) = &watch {
        meta["watch"] = json!(ids);
    }
    println!("{meta}");
    for line in lines {
        let batch: Batch = serde_json::from_str(&line?)?;
        if batch.from != network.tick || batch.to <= batch.from {
            return Err("out of sequence".into());
        }
        let new_maps = if let Some(ids) = batch.watch {
            let selected = maps(&network, Some(&ids))?;
            watch = Some(ids);
            Some(selected)
        } else {
            None
        };
        let mut results = vec![];
        for value in batch.commands {
            let result = serde_json::from_value::<Command>(value)
                .map_err(|_| "invalid command")
                .and_then(|cmd| network.apply(&cmd));
            results.push(result.err());
        }
        while network.tick < batch.to {
            network.step();
        }
        let snapshot =
            network.snapshot_for(|id| watch.as_ref().is_none_or(|ids| ids.contains(&id)));
        let mut reply = json!({"results":results,"state":snapshot});
        if let Some(ids) = &watch {
            reply["watch"] = json!(ids);
            reply["totals"] = crate::scale::totals(&network);
        }
        if let Some(new_maps) = new_maps {
            reply["maps"] = json!(new_maps);
        }
        println!("{reply}");
    }
    Ok(())
}
