//! Two independently readable generations. A failed, interrupted or out of
//! space write must leave the previous checkpoint usable. Never open a save
//! for writing until its format and current head have been checked.
use base64::{Engine, engine::general_purpose::STANDARD};
use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};
use serde::{Serialize, de::DeserializeOwned};
use std::io::{Read, Write};

mod audio;
pub(super) use audio::install_audio;

// Bump the relevant writer whenever an older build could lose state on
// re-save, including new fields for which serde supplies defaults on read.
// Keep the two streams independent. Weekly scores have no cabinet state.
const COMPANY_VERSION: u32 = 4;
const WEEKLY_VERSION: u32 = 1;
const MAX_PLAIN: u64 = 128 * 1024 * 1024;
const MAX_ENCODED: u64 = 48 * 1024 * 1024;
const CONFLICT: &str = "Another game saved here. Reopen to load its changes.";
const DAMAGED: &str = "Could not read the save. Save manually to replace it.";
const INCOMPATIBLE: &str = "This version can't restore your save. Both copies are protected.";
const OLDER: &str =
    "This save is from an earlier build. Start a new company and save manually to replace it.";
const NEWER: &str = "This save needs a newer version of Kilowatt Tycoon.";

#[derive(Debug, Clone)]
pub(super) enum Device {
    Off,
    #[cfg(not(target_arch = "wasm32"))]
    Folder(std::path::PathBuf),
    #[cfg(target_arch = "wasm32")]
    Browser,
}

impl Device {
    pub(super) fn enabled(&self) -> bool {
        !matches!(self, Self::Off)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn local() -> Self {
        use std::{env, path::PathBuf};
        let var = |name| {
            env::var_os(name)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        if env::var_os("KW_NO_SAVE").is_some() {
            return Self::Off;
        }
        if let Some(folder) = var("KW_SAVE_DIR") {
            return Self::Folder(folder);
        }
        // Captures and test runs must not touch an operator's real company.
        if cfg!(test)
            || env::args().any(|arg| {
                arg == "--screenshot"
                    || ["--verify-", "--catalog-", "--record-"]
                        .iter()
                        .any(|s| arg.starts_with(s))
            })
        {
            return Self::Off;
        }
        #[cfg(target_os = "windows")]
        let root = var("LOCALAPPDATA").or_else(|| var("APPDATA"));
        #[cfg(target_os = "macos")]
        let root = var("HOME").map(|p| p.join("Library/Application Support"));
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        let root = var("XDG_DATA_HOME")
            .filter(|p| p.is_absolute())
            .or_else(|| var("HOME").map(|p| p.join(".local/share")));
        root.map_or(Self::Off, |p| Self::Folder(p.join("Kilowatt Tycoon")))
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn local() -> Self {
        Self::Browser
    }

    #[cfg(target_arch = "wasm32")]
    fn browser(&self) -> Result<web_sys::Storage, String> {
        self.enabled()
            .then(web_sys::window)
            .flatten()
            .and_then(|w| w.local_storage().ok().flatten())
            .ok_or_else(|| "Allow site storage to save this company.".into())
    }

    fn get(&self, key: &str) -> Result<Option<String>, String> {
        #[cfg(target_arch = "wasm32")]
        {
            self.browser()?
                .get_item(key)
                .map_err(|_| "Could not read site storage.".into())
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Self::Folder(dir) = self else {
                return Ok(None);
            };
            let file = match std::fs::File::open(dir.join(key)) {
                Ok(f) => f,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(format!("Could not open save ({})", e.kind())),
            };
            // Bad UTF-8 in a damaged generation should not hide its backup.
            let mut bytes = vec![];
            file.take(MAX_ENCODED + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| format!("Could not read save ({})", e.kind()))?;
            Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn lock(&self) -> Result<std::fs::File, String> {
        let Self::Folder(dir) = self else {
            return Err("Saving is disabled.".into());
        };
        std::fs::create_dir_all(dir).map_err(|_| "Could not create the save folder.".to_owned())?;
        let lock = std::fs::File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join("save.lock"))
            .map_err(|_| "The save folder isn't writable.".to_owned())?;
        lock.try_lock()
            .map_err(|_| "Another game is saving. Try again.".to_owned())?;
        Ok(lock)
    }

    fn put(&self, key: &str, data: &str) -> Result<(), String> {
        #[cfg(target_arch = "wasm32")]
        {
            self.browser()?
                .set_item(key, data)
                .map_err(|_| "Site storage is full or blocked. Free space and retry.".to_owned())?;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Self::Folder(dir) = self else {
                return Err("Saving is disabled.".into());
            };
            let temp = dir.join(format!("{key}.tmp"));
            let write = || -> std::io::Result<()> {
                let mut file = std::fs::File::create(&temp)?;
                file.write_all(data.as_bytes())?;
                file.sync_all()?;
                drop(file);
                std::fs::rename(&temp, dir.join(key))?;
                #[cfg(unix)]
                if let Ok(parent) = std::fs::File::open(dir) {
                    let _ = parent.sync_all();
                }
                Ok(())
            };
            if let Err(e) = write() {
                let _ = std::fs::remove_file(temp);
                return Err(format!("Could not save ({}). Retry when ready.", e.kind()));
            }
        }
        if self.get(key)?.as_deref() != Some(data) {
            return Err("Could not verify the save. The previous copy is safe.".into());
        }
        Ok(())
    }
}

/// The sequence number and data share an integrity check so a damaged header
/// cannot cause a good backup to be overwritten.
fn checksum(version: u32, sequence: u64, data: &[u8]) -> u32 {
    let mut h = crc32fast::Hasher::new();
    // Weekly results are a separate stream. Only company checksums include the version.
    if version != WEEKLY_VERSION {
        h.update(&version.to_le_bytes());
    }
    h.update(&sequence.to_le_bytes());
    h.update(data);
    h.finalize()
}

fn encode(version: u32, sequence: u64, json: &[u8]) -> Result<String, String> {
    if json.len() as u64 > MAX_PLAIN {
        return Err("Company exceeds the save limit.".into());
    }
    let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
    let bytes = z
        .write_all(json)
        .and_then(|()| z.finish())
        .map_err(|_| "Could not compress the save.".to_owned())?;
    let s = format!(
        "KWT{version}:{sequence}:{}:{}",
        checksum(version, sequence, &bytes),
        STANDARD.encode(bytes)
    );
    if s.len() as u64 > MAX_ENCODED {
        return Err("Company exceeds the save limit.".into());
    }
    Ok(s)
}

/// A damaged envelope can be recovered from the other copy. Intact bytes
/// with an unsupported schema must not be rotated out.
fn decode<T: DeserializeOwned>(version: u32, raw: &str) -> Option<(u64, serde_json::Result<T>)> {
    if raw.len() as u64 > MAX_ENCODED {
        return None;
    }
    let mut parts = raw.splitn(3, ':');
    let seq: u64 = parts.next()?.parse().ok()?;
    let check: u32 = parts.next()?.parse().ok()?;
    let bytes = STANDARD.decode(parts.next()?).ok()?;
    if checksum(version, seq, &bytes) != check {
        return None;
    }
    let mut json = Vec::new();
    ZlibDecoder::new(bytes.as_slice())
        .take(MAX_PLAIN + 1)
        .read_to_end(&mut json)
        .ok()?;
    if json.len() as u64 > MAX_PLAIN {
        return None;
    }
    Some((seq, serde_json::from_slice(&json)))
}

#[derive(Debug)]
pub(super) struct Slot {
    version: u32,
    keys: [String; 2],
    observed: Option<[Option<u32>; 2]>,
    newest: Option<(usize, u64)>,
    last_json: Option<u32>,
    protected: Option<&'static str>,
    pub recovered: bool,
}

impl Slot {
    pub(super) fn company() -> Self {
        Self::new("company", COMPANY_VERSION)
    }

    pub(super) fn weekly() -> Self {
        Self::new("weekly", WEEKLY_VERSION)
    }

    pub(super) fn new(name: &str, version: u32) -> Self {
        Self {
            version,
            keys: ["a", "b"].map(|letter| format!("kwtycoon.{name}.{letter}")),
            observed: None,
            newest: None,
            last_json: None,
            protected: None,
            recovered: false,
        }
    }

    fn read_pair(&self, device: &Device) -> Result<[Option<String>; 2], String> {
        Ok([device.get(&self.keys[0])?, device.get(&self.keys[1])?])
    }

    pub(super) fn revision(&self) -> Option<[Option<u32>; 2]> {
        self.observed
    }

    pub(super) fn read<T: DeserializeOwned>(
        &mut self,
        device: &Device,
        validate: impl Fn(&T) -> bool,
    ) -> Result<Option<T>, String> {
        self.observed = None;
        self.newest = None;
        self.last_json = None;
        self.recovered = false;
        self.protected = None;
        // A training session has no slots and needs no browser storage access.
        if !device.enabled() {
            return Ok(None);
        }
        let pair = self.read_pair(device)?;
        self.observed = Some(fingerprints(&pair));
        let mut record = None;
        let mut unsupported: Option<u64> = None;
        let mut older = false;
        for (i, raw) in pair.iter().enumerate() {
            let Some(raw) = raw else { continue };
            let (tag, payload) = raw.split_once(':').unwrap_or((raw, ""));
            let Some(version) = tag.strip_prefix("KWT").and_then(|n| n.parse::<u32>().ok()) else {
                self.recovered = true;
                continue;
            };
            if version > self.version {
                self.protected = Some(NEWER);
                self.recovered = false;
                return Err(NEWER.into());
            }
            if version < self.version {
                // A pre-release company may be replaced only by an explicit
                // manual save. Never feed it to the current deserializer.
                older = true;
                self.recovered = true;
                continue;
            }
            let Some((seq, decoded)) = decode::<T>(version, payload).filter(|(seq, _)| *seq > 0)
            else {
                self.recovered = true;
                continue;
            };
            let result = decoded.inspect_err(|e| {
                bevy::log::warn!("Incompatible checkpoint {}: {e}", self.keys[i]);
            });
            if let Ok(item) = result
                && validate(&item)
            {
                if self.newest.is_none_or(|(_, latest)| seq > latest) {
                    self.newest = Some((i, seq));
                    record = Some(item);
                }
            } else {
                unsupported = Some(unsupported.map_or(seq, |old| old.max(seq)));
            }
        }
        if unsupported.is_some_and(|seq| self.newest.is_none_or(|(_, latest)| seq >= latest)) {
            self.protected = Some(INCOMPATIBLE);
            self.recovered = false;
            return Err(INCOMPATIBLE.into());
        }
        if self.recovered && record.is_none() {
            return Err(if older { OLDER } else { DAMAGED }.into());
        }
        Ok(record)
    }

    pub(super) fn write<T: Serialize + DeserializeOwned>(
        &mut self,
        device: &Device,
        item: &T,
        manual: bool,
    ) -> Result<(), String> {
        if let Some(reason) = self.protected {
            return Err(reason.into());
        }
        if self.recovered && self.newest.is_none() && !manual {
            return Err(DAMAGED.into());
        }
        let (next, seq) = match self.newest {
            Some((i, seq)) => (1 - i, seq.checked_add(1).ok_or(DAMAGED)?),
            None => (0, 1),
        };
        let json = serde_json::to_vec(item).map_err(|e| format!("Could not save ({e})"))?;
        // Non-finite floats in a live component become null in JSON. Never
        // publish such a generation as saved or rotate out a usable backup.
        serde_json::from_slice::<T>(&json).map_err(|e| {
            bevy::log::warn!("Save cannot be restored: {e}");
            "Could not verify the save. The previous copy is safe.".to_owned()
        })?;
        let digest = crc32fast::hash(&json);
        let data = encode(self.version, seq, &json)?;
        #[cfg(not(target_arch = "wasm32"))]
        let _guard = device.lock()?;
        let mut seen = fingerprints(&self.read_pair(device)?);
        if self.observed != Some(seen) && !(self.observed.is_none() && seen == [None, None]) {
            return Err(CONFLICT.into());
        }
        if self.last_json == Some(digest) && !self.recovered {
            return Ok(());
        }
        device.put(&self.keys[next], &data)?;
        seen[next] = Some(crc32fast::hash(data.as_bytes()));
        // Explicitly replacing two unreadable copies should not keep showing
        // a recovery warning every launch. The first copy is already durable.
        if self.recovered
            && self.newest.is_none()
            && device.put(&self.keys[1 - next], &data).is_ok()
        {
            seen[1 - next] = seen[next];
        }
        self.observed = Some(seen);
        self.newest = Some((next, seq));
        self.last_json = Some(digest);
        self.recovered = false;
        Ok(())
    }
}

fn fingerprints(pair: &[Option<String>; 2]) -> [Option<u32>; 2] {
    pair.each_ref()
        .map(|entry| entry.as_ref().map(|s| crc32fast::hash(s.as_bytes())))
}
