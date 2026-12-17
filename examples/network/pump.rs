//! Private pipe to the local adapter. Only the host owns this descriptor.
//! Each reply represents one completed network boundary.
use kilowatt_tycoon::{resources::SiteGrid, systems::headless::*};
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::{self, BufRead};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch {
    from: u64,
    to: u64,
    commands: Vec<Value>,
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut lines = io::stdin().lock().lines();
    let initial = lines.next().ok_or("missing configuration")??;
    let mut network = Network::new(serde_json::from_str(&initial)?)?;
    let mut maps = vec![];
    for s in network.sites.values() {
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
    println!("{}", json!({"version":4,"hz":HZ,"maps":maps}));
    for line in lines {
        let batch: Batch = serde_json::from_str(&line?)?;
        if batch.from != network.tick || batch.to <= batch.from {
            return Err("out of sequence".into());
        }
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
        let snapshot = network.snapshot();
        println!("{}", json!({"results":results,"state":snapshot}));
    }
    Ok(())
}
