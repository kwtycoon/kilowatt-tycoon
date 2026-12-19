//! Test-only library consumer. The JS test owns the clock and checkpoint bytes.
#![cfg(target_arch = "wasm32")]

use kwt_server::{Command, Config, HZ, Layout, Network};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct Trial(Network);

#[wasm_bindgen]
impl Trial {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Result<Self, String> {
        let sites = Layout::ALL
            .iter()
            .copied()
            .enumerate()
            .map(|(i, layout)| Config {
                seed: 42,
                random_faults: false,
                supervised: layout == Layout::Express,
                arrivals_until: HZ,
                ..Config::accelerated(i as u32 + 1, layout)
            })
            .collect();
        Network::new(sites).map(Self)
    }

    pub fn apply(&mut self, command: &str) -> Result<(), String> {
        self.0
            .apply(&Command::from_json(command).map_err(|e| e.to_string())?)
            .map_err(str::to_owned)
    }

    pub fn execute(&mut self, command: &str) -> Result<String, String> {
        serde_json::to_string(
            &self
                .0
                .execute(&Command::from_json(command).map_err(|e| e.to_string())?),
        )
        .map_err(|e| e.to_string())
    }

    pub fn events_since(&self, after: u64) -> Result<String, String> {
        let batch = self.0.events_since(after).map_err(|e| e.to_string())?;
        serde_json::to_string(&batch).map_err(|e| e.to_string())
    }

    pub fn advance(&mut self, ticks: u32) -> Result<String, String> {
        if u64::from(ticks) > HZ {
            return Err("at most one simulated second per batch".into());
        }
        for _ in 0..ticks {
            self.0.step();
        }
        Ok(self.0.snapshot_for(|_| true).to_string())
    }

    pub fn checkpoint(&mut self) -> Result<String, String> {
        self.0.checkpoint()
    }

    pub fn restore(checkpoint: &str) -> Result<Self, String> {
        Network::restore(checkpoint).map(Self)
    }
}
