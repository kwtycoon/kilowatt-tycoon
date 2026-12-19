//! Typed observations shared by native clients and embedders.
use crate::{CompanyFrame, Property};
use bevy::prelude::Vec2;
use kwt_server::{EventBatch, Layout, NetworkId, Outlet, Visit, operations::Calendar};
use serde::Deserialize;
use std::collections::BTreeMap;

/// The part of Network::snapshot_for consumed by the game. No checkpoint
/// internals, credentials or transport details are needed on a client.
#[derive(Clone, Deserialize)]
pub struct Snapshot {
    #[serde(default)]
    pub interface_version: Option<u32>,
    pub network_id: NetworkId,
    pub clock: kwt_server::NetworkClock,
    pub event_cursor: u64,
    #[serde(default)]
    pub transitions: Option<EventBatch>,
    pub tick: u64,
    pub sites: Vec<Site>,
    pub cash_cents: i64,
    pub delivered_wh: f64,
    pub calendar: Calendar,
    #[serde(default)]
    pub company: Option<CompanyFrame>,
}

#[derive(Clone, Deserialize)]
pub struct Site {
    pub id: u32,
    pub name: String,
    pub layout: Layout,
    pub layout_revision: [u8; 32],
    #[serde(default)]
    pub installation: u64,
    #[serde(default)]
    pub lot: Option<kwt_engine::grid::SiteGrid>,
    #[serde(default)]
    pub property: Option<Property>,
    pub tick: u64,
    pub utc_offset_seconds: i32,
    pub local_seconds: f32,
    #[serde(default)]
    pub period: u32,
    pub price: f32,
    pub limit: f32,
    pub grid: kwt_engine::energy::GridImport,
    #[serde(default)]
    pub phases: kwt_engine::power::PhaseLoads,
    #[serde(default)]
    pub voltage: kwt_engine::power::VoltageState,
    pub energy: kwt_engine::energy::EnergyBalance,
    pub sessions: u64,
    pub import_limit_kw: Option<f32>,
    pub visits: BTreeMap<String, Visit>,
    pub outlets: Vec<Outlet>,
    pub incidents: Vec<Option<u64>>,
    pub technician: Technician,
    /// Optional pedestrians outside the station's vehicle simulation.
    #[serde(default)]
    pub people: BTreeMap<String, Person>,
}

#[derive(Clone, Deserialize)]
pub struct Technician {
    pub position: Option<Vec2>,
    pub state: kwt_engine::technician::TechStatus,
    pub remaining: Option<f32>,
}

#[derive(Clone, Deserialize)]
pub struct Person {
    pub position: Vec2,
    pub heading: f32,
    pub metres: f32,
    pub look: u8,
}
