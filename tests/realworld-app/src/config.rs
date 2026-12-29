use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use rand::Rng;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GatewayConfig {
    pub node_id: String,
    pub device_id_pattern: String,
    pub metric_pattern: String,
    pub alert_threshold: f64,
}

impl Default for GatewayConfig {
    fn default() -> Self {
        Self {
            node_id: "edge-gw-01".to_string(),
            device_id_pattern: r"^[a-z]{2,8}-[0-9]{3,5}$".to_string(),
            metric_pattern: r"^[a-z][a-z0-9_]{1,31}$".to_string(),
            alert_threshold: 75.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct DeviceStats {
    pub samples: u64,
    pub alerts: u64,
    pub last_metric: String,
    pub last_value: f64,
    pub min_value: f64,
    pub max_value: f64,
    pub last_seq: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct GatewayStateSnapshot {
    pub node_id: String,
    pub revision: u64,
    pub total_ingested: u64,
    pub total_rejected: u64,
    pub alerts_triggered: u64,
    pub devices: BTreeMap<String, DeviceStats>,
}

pub fn atomic_write_bytes(target: &Path, data: &[u8]) -> io::Result<usize> {
    if let Some(parent) = target.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let nonce: u64 = rand::rng().random();
    let file_name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("state");
    let tmp_name = format!(".{file_name}.tmp.{}.{nonce:016x}", std::process::id());
    let tmp_path: PathBuf = match target.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.join(tmp_name),
        _ => PathBuf::from(tmp_name),
    };

    let write_res = (|| -> io::Result<()> {
        let mut f = File::create(&tmp_path)?;
        f.write_all(data)?;
        if let Err(err) = f.sync_all() {
            if err.kind() != io::ErrorKind::Unsupported
                && err.kind() != io::ErrorKind::InvalidInput
            {
                return Err(err);
            }
        }
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    if let Err(err) = fs::rename(&tmp_path, target) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    Ok(data.len())
}

pub fn save_config(path: &Path, cfg: &GatewayConfig) -> Result<usize, String> {
    let bytes = serde_json::to_vec_pretty(cfg).map_err(|e| format!("serialize config: {e}"))?;
    atomic_write_bytes(path, &bytes).map_err(|e| format!("write config {}: {e}", path.display()))
}

pub fn load_or_create_config(path: &Path) -> Result<GatewayConfig, String> {
    if path.exists() {
        let raw =
            fs::read_to_string(path).map_err(|e| format!("read config {}: {e}", path.display()))?;
        serde_json::from_str(&raw).map_err(|e| format!("parse config {}: {e}", path.display()))
    } else {
        let cfg = GatewayConfig::default();
        save_config(path, &cfg)?;
        Ok(cfg)
    }
}

pub fn save_state(path: &Path, snap: &GatewayStateSnapshot) -> Result<usize, String> {
    let bytes = serde_json::to_vec_pretty(snap).map_err(|e| format!("serialize state: {e}"))?;
    atomic_write_bytes(path, &bytes).map_err(|e| format!("write state {}: {e}", path.display()))
}

pub fn load_state(path: &Path) -> Result<Option<GatewayStateSnapshot>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let raw =
        fs::read_to_string(path).map_err(|e| format!("read state {}: {e}", path.display()))?;
    let snap = serde_json::from_str(&raw)
        .map_err(|e| format!("parse state {}: {e}", path.display()))?;
    Ok(Some(snap))
}
