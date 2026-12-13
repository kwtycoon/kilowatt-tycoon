//! Append each charger's messages to `ocpp_datastream/<charger>.jsonl` in the
//! working directory, one JSON message a line.
use std::{collections::BTreeMap, fs, io::Write, path::Path};

use bevy::prelude::*;

use super::ocpp::Ocpp;

const FOLDER: &str = "ocpp_datastream";

pub(super) fn write_log(ocpp: Res<Ocpp>, mut written: Local<usize>) {
    let mut files: BTreeMap<&str, String> = BTreeMap::new();
    for row in ocpp.log.since(&mut written) {
        let text = files.entry(&row.charge_point_id).or_default();
        text.push_str(&row.msg);
        text.push('\n');
    }
    for (charger, text) in files {
        if let Err(e) = append(charger, &text) {
            warn!("OCPP: could not write {FOLDER}/{charger}.jsonl: {e}");
        }
    }
}

fn append(charger: &str, text: &str) -> std::io::Result<()> {
    let allowed = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_');
    let name = charger.replace(|c| !allowed(c), "_");
    fs::create_dir_all(FOLDER)?;
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(Path::new(FOLDER).join(format!("{name}.jsonl")))?;
    file.write_all(text.as_bytes())
}
