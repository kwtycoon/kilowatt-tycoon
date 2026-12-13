//! Staged downloads for a 3D browser game. Keep all required loading assets
//! independent of the menu signal so the picker can always open.
use bevy::asset::io::{
    AssetReader, AssetReaderError, PathStream, Reader, VecReader, wasm::HttpWasmAssetReader,
};
use std::path::Path;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name = useFullQuality)]
    pub(super) fn full_quality() -> bool;
    #[wasm_bindgen(js_name = gameArtRoot)]
    pub(super) fn art_root() -> String;
    #[wasm_bindgen(js_name = stationLotBuilt)]
    pub(super) fn lot_built();
    #[wasm_bindgen(js_name = whenStationVisible)]
    async fn station_visible();
    #[wasm_bindgen(js_name = whenLocationPhotosNeeded)]
    async fn location_photos();
    #[wasm_bindgen(js_name = showLocationPhotos)]
    pub(super) fn show_location_photos();
    #[wasm_bindgen(js_name = showStationEntry)]
    pub(super) fn station_ready() -> bool;
    #[wasm_bindgen(js_name = enableClassicArt)]
    pub(super) fn enable_classic_art();
    #[wasm_bindgen(js_name = whenClassicArtNeeded)]
    async fn classic_art();
    #[wasm_bindgen(js_name = nextAssetFrame)]
    async fn next_asset_frame();
    #[wasm_bindgen(catch, js_name = readStartupAsset)]
    async fn startup_asset(path: &str, station: bool, root: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_name = loadGameModel)]
    async fn model(path: &str) -> Result<js_sys::Uint8Array, JsValue>;
}

// These sprite families have no role in the perspective world, HUD or
// Tiled dependency graph. Keep their handles for an F6 camera switch.
fn overhead_sprite(path: &Path) -> bool {
    path.starts_with("vehicles") || path.starts_with("props")
}

// The 3D radial menu and fire notifications also use these images.
// Fetch them once the station is visible, even if the camera never changes.
fn station_sprite(path: &Path) -> bool {
    path.starts_with("chargers") || path.starts_with("vfx")
}

pub(super) fn defer_sprites(
    mut loading: bevy::prelude::ResMut<kilowatt_tycoon::states::LoadingData>,
) {
    loading.tracked_assets.retain(|asset| {
        let path = Path::new(&asset.path);
        !overhead_sprite(path) && !station_sprite(path)
    });
}

pub(super) struct WebAssets {
    pub http: HttpWasmAssetReader,
    pub root: String,
}

impl AssetReader for WebAssets {
    async fn read<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        let reader: Box<dyn Reader> =
            if path.starts_with("v2/art") && path.extension().is_some_and(|e| e == "glb") {
                let bytes = model(&path.to_string_lossy()).await.map_err(|e| {
                    std::io::Error::other(format!("Failed to load {}: {e:?}", path.display()))
                })?;
                Box::new(VecReader::new(bytes.to_vec()))
            } else {
                // Do not put terrain textures or catalog cards ahead of the
                // operator portraits, font and required map dependencies.
                let classic = overhead_sprite(path)
                    || path == Path::new("ui/splash_background.png")
                    || path.to_str().is_some_and(|p| {
                        p.starts_with("characters/character_robber")
                            || p.starts_with("characters/character_hacker")
                    });
                let scenery = path.strip_prefix("v2/art").is_ok_and(|art| {
                    ["lighting", "botany", "neighborhood", "upgrades", "addons"]
                        .iter()
                        .any(|dir| art.starts_with(dir))
                });
                // Ground cannot wait for the model decode queue. Snow is
                // requested only on entering Frostpeak, never at other sites.
                let ground = path == Path::new("v2/art/lighting/albedo.jpg")
                    || path == Path::new("v2/art/neighborhood/lawn.png")
                    || path == Path::new("v2/art/neighborhood/snow.png");
                let station = station_sprite(path);
                let optional = !ground
                    && !path.extension().is_some_and(|e| e == "wgsl")
                    && (station || scenery || path.starts_with("characters"));
                if classic {
                    classic_art().await;
                } else if path.starts_with("v2/live/locations")
                    && path != Path::new("v2/live/locations/first-street.jpg")
                {
                    location_photos().await;
                } else if optional {
                    station_visible().await;
                }
                if let Ok(bytes) = startup_asset(&path.to_string_lossy(), station, &self.root)
                    .await
                    .map_err(|e| {
                        std::io::Error::other(format!("Failed to read {}: {e:?}", path.display()))
                    })?
                    .dyn_into::<js_sys::Uint8Array>()
                {
                    if station {
                        next_asset_frame().await;
                    }
                    Box::new(VecReader::new(bytes.to_vec()))
                } else {
                    let reader = self.http.read(path).await?;
                    if classic || optional {
                        next_asset_frame().await;
                    }
                    Box::new(reader)
                }
            };
        Ok(reader)
    }

    async fn read_meta<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        self.http.read_meta(path).await
    }

    async fn read_directory<'a>(
        &'a self,
        path: &'a Path,
    ) -> Result<Box<PathStream>, AssetReaderError> {
        self.http.read_directory(path).await
    }

    async fn is_directory<'a>(&'a self, path: &'a Path) -> Result<bool, AssetReaderError> {
        self.http.is_directory(path).await
    }
}
