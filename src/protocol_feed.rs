//! Shared browser transport for the three read-only protocol feeds.
use js_sys::{Array, Reflect};
use serde::Serialize;
use wasm_bindgen::{JsCast, JsValue};

fn as_array<T: Serialize>(items: &[T]) -> Option<Array> {
    let json = serde_json::to_string(items).ok()?;
    js_sys::JSON::parse(&json).ok()?.dyn_into().ok()
}

/// Several Bevy updates can run between browser paints. Keep earlier
/// unread messages until the curtain drains the batch. Bound the backlog
/// just like the Rust logs if the page has no consumer. The latest messages
/// always go out, even if a whole site reports an outage at once.
pub fn publish<T: Serialize>(key: &str, log: &[T], drained: usize, cursor: &mut usize) {
    const MAX_PENDING: u32 = 2_000;
    let end = drained + log.len();
    if end == *cursor {
        return;
    }
    let start = if *cursor > end {
        0
    } else {
        cursor.saturating_sub(drained)
    };
    let (Some(window), Some(mut batch)) = (web_sys::window(), as_array(&log[start..])) else {
        return;
    };
    let key = JsValue::from_str(key);
    if let Ok(previous) = Reflect::get(&window, &key)
        && let Some(pending) = previous.dyn_ref::<Array>()
    {
        let unread = pending.length();
        let excess = (unread + batch.length()).saturating_sub(MAX_PENDING);
        batch = pending.slice(excess.min(unread), unread).concat(&batch);
    }
    if Reflect::set(&window, &key, &batch) == Ok(true) {
        *cursor = end;
    }
}

#[cfg(feature = "ocpp")]
pub fn publish_ports(ports: &[crate::ocpp::ports_registry::PortEntry]) {
    if let (Some(window), Some(snapshot)) = (web_sys::window(), as_array(ports)) {
        let _ = Reflect::set(&window, &"__kwtycoon_ocpp_ports".into(), &snapshot);
    }
}
