use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use parking_lot::{Condvar, Mutex, RwLock};
use rand::Rng;
use regex::Regex;
use serde::{Deserialize, Serialize};
use tracing::{debug, info, warn};

use crate::config::{
    load_state, save_state, DeviceStats, GatewayConfig, GatewayStateSnapshot,
};

pub struct AlertSignal {
    pub count: Mutex<u64>,
    pub condvar: Condvar,
}

pub struct AppState {
    pub config: GatewayConfig,
    pub state_path: PathBuf,
    pub started_at: Instant,
    pub device_id_re: Regex,
    pub metric_re: Regex,
    pub snapshot: RwLock<GatewayStateSnapshot>,
    pub alert_signal: AlertSignal,
}

impl AppState {
    pub fn initialize(config: GatewayConfig, state_path: PathBuf) -> Result<Arc<Self>, String> {
        let device_id_re = Regex::new(&config.device_id_pattern)
            .map_err(|e| format!("invalid device_id_pattern: {e}"))?;
        let metric_re = Regex::new(&config.metric_pattern)
            .map_err(|e| format!("invalid metric_pattern: {e}"))?;

        let snapshot = match load_state(&state_path)? {
            Some(s) => s,
            None => GatewayStateSnapshot {
                node_id: config.node_id.clone(),
                ..GatewayStateSnapshot::default()
            },
        };
        let initial_alerts = snapshot.alerts_triggered;

        Ok(Arc::new(Self {
            config,
            state_path,
            started_at: Instant::now(),
            device_id_re,
            metric_re,
            snapshot: RwLock::new(snapshot),
            alert_signal: AlertSignal {
                count: Mutex::new(initial_alerts),
                condvar: Condvar::new(),
            },
        }))
    }

    pub fn persist(&self) -> Result<(u64, usize), String> {
        let snap = {
            let mut guard = self.snapshot.write();
            guard.revision += 1;
            guard.clone()
        };
        let bytes = save_state(&self.state_path, &snap)?;
        Ok((snap.revision, bytes))
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct HealthResponse {
    pub status: String,
    pub node_id: String,
    pub cpus_num_cpus: usize,
    pub cpus_physical: usize,
    pub cpus_std: usize,
    pub uptime_ms: u64,
    pub revision: u64,
    pub total_ingested: u64,
    pub alerts_triggered: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TelemetryRequest {
    pub device_id: String,
    pub metric: String,
    pub value: f64,
    pub seq: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TelemetryResponse {
    pub accepted: bool,
    pub request_id: String,
    pub alert: bool,
    pub total_ingested: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ErrorResponse {
    pub error: String,
    pub request_id: String,
}

#[derive(Debug, Deserialize)]
pub struct DeviceQuery {
    pub pattern: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DevicesResponse {
    pub count: usize,
    pub devices: BTreeMap<String, DeviceStats>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct FlushResponse {
    pub persisted: bool,
    pub revision: u64,
    pub bytes: usize,
}

fn next_request_id() -> String {
    let v: u64 = rand::rng().random();
    format!("req-{v:016x}")
}

pub fn build_router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/api/v1/health", get(handle_health))
        .route("/api/v1/telemetry", post(handle_telemetry))
        .route("/api/v1/devices", get(handle_devices))
        .route("/api/v1/flush", post(handle_flush))
        .with_state(state)
}

async fn handle_health(State(state): State<Arc<AppState>>) -> Json<HealthResponse> {
    let snap = state.snapshot.read();
    let cpus_std = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(0);
    Json(HealthResponse {
        status: "ok".to_string(),
        node_id: state.config.node_id.clone(),
        cpus_num_cpus: num_cpus::get(),
        cpus_physical: num_cpus::get_physical(),
        cpus_std,
        uptime_ms: state.started_at.elapsed().as_millis() as u64,
        revision: snap.revision,
        total_ingested: snap.total_ingested,
        alerts_triggered: snap.alerts_triggered,
    })
}

async fn handle_telemetry(
    State(state): State<Arc<AppState>>,
    Json(req): Json<TelemetryRequest>,
) -> Result<Json<TelemetryResponse>, (StatusCode, Json<ErrorResponse>)> {
    let request_id = next_request_id();
    if !state.device_id_re.is_match(&req.device_id) {
        let mut snap = state.snapshot.write();
        snap.total_rejected += 1;
        warn!(request_id = %request_id, device_id = %req.device_id, "rejected invalid device_id");
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse {
                error: format!("invalid device_id: {}", req.device_id),
                request_id,
            }),
        ));
    }
    if !state.metric_re.is_match(&req.metric) {
        let mut snap = state.snapshot.write();
        snap.total_rejected += 1;
        warn!(request_id = %request_id, metric = %req.metric, "rejected invalid metric");
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse {
                error: format!("invalid metric: {}", req.metric),
                request_id,
            }),
        ));
    }
    if !req.value.is_finite() {
        let mut snap = state.snapshot.write();
        snap.total_rejected += 1;
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse {
                error: "non-finite value".to_string(),
                request_id,
            }),
        ));
    }

    let alert = req.value >= state.config.alert_threshold;
    let total_ingested = {
        let mut snap = state.snapshot.write();
        snap.total_ingested += 1;
        if alert {
            snap.alerts_triggered += 1;
        }
        snap.devices
            .entry(req.device_id.clone())
            .and_modify(|d| {
                d.samples += 1;
                if alert {
                    d.alerts += 1;
                }
                d.last_metric = req.metric.clone();
                d.last_value = req.value;
                if req.value < d.min_value {
                    d.min_value = req.value;
                }
                if req.value > d.max_value {
                    d.max_value = req.value;
                }
                d.last_seq = req.seq;
            })
            .or_insert_with(|| DeviceStats {
                samples: 1,
                alerts: u64::from(alert),
                last_metric: req.metric.clone(),
                last_value: req.value,
                min_value: req.value,
                max_value: req.value,
                last_seq: req.seq,
            });
        snap.total_ingested
    };

    if alert {
        let mut count = state.alert_signal.count.lock();
        *count += 1;
        state.alert_signal.condvar.notify_all();
    }

    debug!(
        request_id = %request_id,
        device_id = %req.device_id,
        metric = %req.metric,
        value = req.value,
        alert,
        "telemetry ingested"
    );

    Ok(Json(TelemetryResponse {
        accepted: true,
        request_id,
        alert,
        total_ingested,
    }))
}

async fn handle_devices(
    State(state): State<Arc<AppState>>,
    Query(q): Query<DeviceQuery>,
) -> Result<Json<DevicesResponse>, (StatusCode, Json<ErrorResponse>)> {
    let filter = match q.pattern {
        Some(ref p) => match Regex::new(p) {
            Ok(re) => Some(re),
            Err(e) => {
                return Err((
                    StatusCode::BAD_REQUEST,
                    Json(ErrorResponse {
                        error: format!("invalid pattern: {e}"),
                        request_id: next_request_id(),
                    }),
                ));
            }
        },
        None => None,
    };

    let snap = state.snapshot.read();
    let devices: BTreeMap<String, DeviceStats> = snap
        .devices
        .iter()
        .filter(|(k, _)| filter.as_ref().is_none_or(|re| re.is_match(k)))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let count = devices.len();
    Ok(Json(DevicesResponse { count, devices }))
}

async fn handle_flush(
    State(state): State<Arc<AppState>>,
) -> Result<Json<FlushResponse>, (StatusCode, Json<ErrorResponse>)> {
    match state.persist() {
        Ok((revision, bytes)) => {
            info!(revision, bytes, "state persisted atomically");
            Ok(Json(FlushResponse {
                persisted: true,
                revision,
                bytes,
            }))
        }
        Err(err) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: err,
                request_id: next_request_id(),
            }),
        )),
    }
}
