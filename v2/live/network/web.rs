//! Synchronous bindings for the embedding page. No URL, credentials,
//! connection management or wire protocol belong to the game.
use bevy::prelude::*;
use kilowatt_tycoon::network::Session;
use std::cell::RefCell;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name = isNetworkGame)]
    pub(super) fn requested() -> bool;
}

thread_local! {
    // The browser runs callbacks between frames. Move the session into the
    // ECS for one frame instead of copying every vehicle into an inbox.
    static BRIDGE: RefCell<Option<Session>> = const { RefCell::new(None) };
}

pub(super) fn install(app: &mut App) {
    BRIDGE.with_borrow_mut(|slot| *slot = Some(Session::default()));
    app.add_systems(PreUpdate, |mut session: ResMut<Session>| {
        BRIDGE.with_borrow_mut(|slot| {
            if let Some(incoming) = slot.take() {
                *session = incoming;
            }
        });
    })
    .add_systems(Last, |mut session: ResMut<Session>| {
        BRIDGE.with_borrow_mut(|slot| *slot = Some(std::mem::take(&mut *session)));
    });
}

fn with_session<T>(f: impl FnOnce(&mut Session) -> Result<T, String>) -> Result<T, JsError> {
    BRIDGE.with_borrow_mut(|slot| {
        let session = slot
            .as_mut()
            .ok_or_else(|| JsError::new("start the game in network mode"))?;
        f(session).map_err(|err| JsError::new(&err))
    })
}

/// The page can check the actual game before acquiring a control grant.
#[wasm_bindgen(js_name = networkCompatibility)]
pub fn compatibility() -> Result<String, JsError> {
    kilowatt_tycoon::network::Company::compatibility()
        .map(|value| value.to_string())
        .map_err(|e| JsError::new(&e))
}

#[wasm_bindgen(js_name = networkSnapshot)]
pub fn snapshot(json: &str, resync: bool) -> Result<(), JsError> {
    with_session(|session| {
        let frame = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if resync {
            session.resync(frame)
        } else {
            session.push(frame)
        }
    })
}

#[wasm_bindgen(js_name = networkControl)]
pub fn control(json: &str) -> Result<(), JsError> {
    with_session(|session| {
        let grant = serde_json::from_str(json).map_err(|e| e.to_string())?;
        session.set_control(grant).map_err(String::from)
    })
}

/// Change only this browser's camera target, just like the station picker.
#[wasm_bindgen(js_name = networkViewSite)]
pub fn view_site(id: u32) -> Result<(), JsError> {
    with_session(|session| session.select(id).map_err(String::from))
}

#[wasm_bindgen(js_name = networkPresent)]
pub fn present(tick: f64) -> Result<(), JsError> {
    with_session(|session| {
        session.present(tick);
        Ok(())
    })
}

/// Optional, host-reported persistence status, independent of simulation ticks.
#[wasm_bindgen(js_name = networkSaveStatus)]
pub fn save_status(json: &str) -> Result<bool, JsError> {
    with_session(|session| {
        let report = serde_json::from_str(json).map_err(|e| e.to_string())?;
        Ok(session.report_save(report))
    })
}

#[wasm_bindgen(js_name = networkDisconnect)]
pub fn disconnect() -> Result<(), JsError> {
    with_session(|session| {
        session.disconnect();
        Ok(())
    })
}

#[wasm_bindgen(js_name = networkTakeIntents)]
pub fn take_intents() -> Result<Option<String>, JsError> {
    with_session(|session| {
        session
            .take_batch()
            .map(|batch| serde_json::to_string(&batch).map_err(|e| e.to_string()))
            .transpose()
    })
}

/// Return the owning company's result using the id at the same index as
/// its command in networkTakeIntents(). It never changes company state.
#[wasm_bindgen(js_name = networkOutcome)]
pub fn outcome(request: u32, json: &str) -> Result<bool, JsError> {
    with_session(|session| {
        let result = serde_json::from_str(json).map_err(|e| e.to_string())?;
        Ok(session.outcome(request, result))
    })
}
