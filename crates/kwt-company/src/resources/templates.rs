use super::{SiteArchetype, SiteGrid};
use bevy::prelude::*;
use kwt_engine::grid::layout::SiteTemplateData;
use std::collections::HashMap;

/// Load a grid from the requesting client's asset store.
pub trait SiteMaps<A> {
    fn grid_for(&self, assets: &A, archetype: SiteArchetype) -> Option<SiteGrid>;
}

/// Cache of parsed site template data for synchronous access
///
/// This is populated after assets finish loading and provides
/// immediate access to template data without async lookups.
#[derive(Resource, Default)]
pub struct SiteTemplateCache {
    pub templates: HashMap<SiteArchetype, SiteTemplateData>,
    /// Flag indicating all templates have been loaded
    pub loaded: bool,
}

impl SiteTemplateCache {
    /// Get a template by archetype
    pub fn get(&self, archetype: SiteArchetype) -> Option<&SiteTemplateData> {
        self.templates.get(&archetype)
    }

    /// Check if a template exists
    pub fn contains(&self, archetype: SiteArchetype) -> bool {
        self.templates.contains_key(&archetype)
    }

    /// Get all available archetypes
    pub fn archetypes(&self) -> impl Iterator<Item = &SiteArchetype> {
        self.templates.keys()
    }
}
