//! Staged downloads for a 3D browser game. Keep all required loading assets
//! on the ordinary HTTP path so they never wait for their own ready signal.
use bevy::asset::io::{
    AssetReader, AssetReaderError, PathStream, Reader, VecReader, wasm::HttpWasmAssetReader,
};
use std::path::Path;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name = whenGameMenuReady)]
    async fn menu_ready();
    #[wasm_bindgen(catch, js_name = loadGameModel)]
    async fn model(path: &str) -> Result<js_sys::Uint8Array, JsValue>;
}

pub(super) struct WebAssets(pub HttpWasmAssetReader);

impl AssetReader for WebAssets {
    async fn read<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        let reader: Box<dyn Reader> =
            if path.starts_with("v2/art") && path.extension().is_some_and(|e| e == "glb") {
                let bytes = model(&path.to_string_lossy()).await.map_err(|e| {
                    std::io::Error::other(format!("Failed to load {}: {e:?}", path.display()))
                })?;
                Box::new(VecReader::new(bytes.to_vec()))
            } else {
                // These sprite sheets and the classic backdrop alone account
                // for ~7 MB. The picker needs the portraits and lot materials.
                if path.starts_with("characters") || path == Path::new("ui/splash_background.png") {
                    menu_ready().await;
                }
                Box::new(self.0.read(path).await?)
            };
        Ok(reader)
    }

    async fn read_meta<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        self.0.read_meta(path).await
    }

    async fn read_directory<'a>(
        &'a self,
        path: &'a Path,
    ) -> Result<Box<PathStream>, AssetReaderError> {
        self.0.read_directory(path).await
    }

    async fn is_directory<'a>(&'a self, path: &'a Path) -> Result<bool, AssetReaderError> {
        self.0.is_directory(path).await
    }
}
