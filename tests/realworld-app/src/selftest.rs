use std::fs;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::{Method, Request, StatusCode};
use hyper_util::rt::TokioIo;
use parking_lot::{Condvar, Mutex, RwLock};
use rand::Rng;
use serde::Serialize;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tracing::info;

use crate::config::{load_or_create_config, load_state, save_config, GatewayConfig};
use crate::service::{
    build_router, AppState, DevicesResponse, ErrorResponse, FlushResponse, HealthResponse,
    TelemetryRequest, TelemetryResponse,
};

#[derive(Debug, Serialize)]
pub struct SelfTestReport {
    pub status: String,
    pub concurrency: usize,
    pub total_http_requests: usize,
    pub valid_ingested: u64,
    pub rejected_invalid: u64,
    pub alerts_triggered: u64,
    pub devices_total: usize,
    pub devices_plc_filtered: usize,
    pub cpus_num_cpus: usize,
    pub cpus_physical: usize,
    pub cpus_std: usize,
    pub parking_lot_ok: bool,
    pub parking_lot_timed_wait_ms: u64,
    pub persistence_reload_ok: bool,
    pub state_revision: u64,
    pub state_bytes: usize,
    pub elapsed_ms: u64,
}

fn verify_parking_lot() -> Result<u64, String> {
    let shared = Arc::new(Mutex::new(0u64));
    let rw = Arc::new(RwLock::new(0u64));
    let mut handles = Vec::new();
    for _ in 0..4 {
        let m = Arc::clone(&shared);
        let r = Arc::clone(&rw);
        handles.push(std::thread::spawn(move || {
            for _ in 0..2_000 {
                *m.lock() += 1;
                *r.write() += 1;
                let _ = *r.read();
            }
        }));
    }
    for h in handles {
        h.join().map_err(|_| "parking_lot stress thread panicked".to_string())?;
    }
    if *shared.lock() != 8_000 || *rw.read() != 8_000 {
        return Err("parking_lot contention count mismatch".to_string());
    }

    let pair = Arc::new((Mutex::new(false), Condvar::new()));
    let t0 = Instant::now();
    {
        let mut ready = pair.0.lock();
        let res = pair.1.wait_for(&mut ready, Duration::from_millis(35));
        if !res.timed_out() {
            return Err("parking_lot Condvar::wait_for did not report timeout".to_string());
        }
    }
    let timed_wait_ms = t0.elapsed().as_millis() as u64;
    if timed_wait_ms < 20 {
        return Err(format!(
            "parking_lot Condvar::wait_for returned too early ({timed_wait_ms}ms)"
        ));
    }

    let pair_bg = Arc::clone(&pair);
    let notifier = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(15));
        let mut ready = pair_bg.0.lock();
        *ready = true;
        pair_bg.1.notify_one();
    });

    {
        let mut ready = pair.0.lock();
        while !*ready {
            let res = pair.1.wait_for(&mut ready, Duration::from_secs(2));
            if res.timed_out() && !*ready {
                return Err("parking_lot Condvar::notify_one wakeup timed out".to_string());
            }
        }
    }
    notifier
        .join()
        .map_err(|_| "parking_lot notifier thread panicked".to_string())?;

    Ok(timed_wait_ms)
}

async fn send_http_json(
    sender: &mut hyper::client::conn::http1::SendRequest<Full<Bytes>>,
    addr: SocketAddr,
    method: Method,
    path: &str,
    body: Option<Vec<u8>>,
) -> Result<(StatusCode, Bytes), String> {
    let payload = match body {
        Some(v) => Full::new(Bytes::from(v)),
        None => Full::new(Bytes::new()),
    };
    let req = Request::builder()
        .method(method)
        .uri(path)
        .header("host", addr.to_string())
        .header("content-type", "application/json")
        .body(payload)
        .map_err(|e| format!("build http request {path}: {e}"))?;
    let resp = tokio::time::timeout(Duration::from_secs(5), sender.send_request(req))
        .await
        .map_err(|_| format!("http request timeout on {path}"))?
        .map_err(|e| format!("http request failed on {path}: {e}"))?;
    let status = resp.status();
    let collected = tokio::time::timeout(Duration::from_secs(5), resp.into_body().collect())
        .await
        .map_err(|_| format!("http body timeout on {path}"))?
        .map_err(|e| format!("http body read error on {path}: {e}"))?;
    Ok((status, collected.to_bytes()))
}

async fn open_http1_client(
    addr: SocketAddr,
) -> Result<
    (
        hyper::client::conn::http1::SendRequest<Full<Bytes>>,
        tokio::task::JoinHandle<()>,
    ),
    String,
> {
    let stream = tokio::time::timeout(Duration::from_secs(5), TcpStream::connect(addr))
        .await
        .map_err(|_| "tcp connect timeout".to_string())?
        .map_err(|e| format!("tcp connect failed: {e}"))?;
    let io = TokioIo::new(stream);
    let (sender, conn) = hyper::client::conn::http1::handshake(io)
        .await
        .map_err(|e| format!("http1 handshake failed: {e}"))?;
    let conn_task = tokio::spawn(async move {
        let _ = conn.await;
    });
    Ok((sender, conn_task))
}

pub async fn run_self_test(
    data_dir: Option<PathBuf>,
    concurrency: usize,
    requests_per_client: usize,
    keep_state: bool,
) -> Result<SelfTestReport, String> {
    let start = Instant::now();

    let cpus_num_cpus = num_cpus::get();
    let cpus_physical = num_cpus::get_physical();
    let cpus_std = std::thread::available_parallelism()
        .map(|n| n.get())
        .map_err(|e| format!("available_parallelism failed: {e}"))?;
    if cpus_num_cpus == 0 || cpus_num_cpus != cpus_std {
        return Err(format!(
            "cpu count mismatch: num_cpus={cpus_num_cpus}, std={cpus_std}"
        ));
    }

    let parking_lot_timed_wait_ms = tokio::task::spawn_blocking(verify_parking_lot)
        .await
        .map_err(|e| format!("parking_lot join error: {e}"))??;

    let (work_dir, auto_created) = match data_dir {
        Some(dir) => (dir, false),
        None => {
            let nonce: u64 = rand::rng().random();
            (
                std::env::temp_dir().join(format!(
                    "realworld-app-selftest-{}-{nonce:08x}",
                    std::process::id()
                )),
                true,
            )
        }
    };

    let result = run_self_test_inner(
        &work_dir,
        concurrency,
        requests_per_client,
        cpus_num_cpus,
        cpus_physical,
        cpus_std,
        parking_lot_timed_wait_ms,
        start,
    )
    .await;

    if auto_created && !keep_state {
        let _ = fs::remove_dir_all(&work_dir);
    }

    result
}

#[allow(clippy::too_many_arguments)]
async fn run_self_test_inner(
    work_dir: &PathBuf,
    concurrency: usize,
    requests_per_client: usize,
    cpus_num_cpus: usize,
    cpus_physical: usize,
    cpus_std: usize,
    parking_lot_timed_wait_ms: u64,
    start: Instant,
) -> Result<SelfTestReport, String> {
    fs::create_dir_all(work_dir)
        .map_err(|e| format!("create work_dir {}: {e}", work_dir.display()))?;
    let cfg_path = work_dir.join("config.json");
    let state_path = work_dir.join("state.json");

    let initial_cfg = GatewayConfig {
        node_id: format!("edge-selftest-{}", std::process::id()),
        alert_threshold: 70.0,
        ..GatewayConfig::default()
    };
    save_config(&cfg_path, &initial_cfg)?;
    let reloaded_cfg = load_or_create_config(&cfg_path)?;
    if reloaded_cfg != initial_cfg {
        return Err("config persistence roundtrip mismatch".to_string());
    }

    let app_state = AppState::initialize(reloaded_cfg.clone(), state_path.clone())?;
    let router = build_router(Arc::clone(&app_state));

    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("bind 127.0.0.1:0 failed: {e}"))?;
    let addr = listener
        .local_addr()
        .map_err(|e| format!("local_addr failed: {e}"))?;

    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
    let server_task = tokio::spawn(async move {
        let _ = axum::serve(listener, router)
            .with_graceful_shutdown(async move {
                let _ = shutdown_rx.await;
            })
            .await;
    });

    info!(%addr, concurrency, requests_per_client, "self-test server listening");

    let mut client_tasks = Vec::with_capacity(concurrency);
    for worker_id in 0..concurrency {
        client_tasks.push(tokio::spawn(async move {
            let (mut sender, conn_task) = open_http1_client(addr).await?;
            let mut local_http = 0usize;
            let mut local_valid = 0u64;
            let mut local_rejected = 0u64;
            let mut local_alerts = 0u64;

            let (st, body) =
                send_http_json(&mut sender, addr, Method::GET, "/api/v1/health", None).await?;
            local_http += 1;
            if st != StatusCode::OK {
                return Err(format!("health returned {st}"));
            }
            let health: HealthResponse = serde_json::from_slice(&body)
                .map_err(|e| format!("parse health json: {e}"))?;
            if health.status != "ok" || health.cpus_num_cpus != cpus_std {
                return Err("health payload validation failed".to_string());
            }

            let prefix = if worker_id % 2 == 0 { "plc" } else { "sensor" };
            let device_id = format!("{prefix}-{:04}", 1000 + worker_id);

            for seq in 0..requests_per_client {
                let value = {
                    let mut rng = rand::rng();
                    if seq % 3 == 0 {
                        rng.random_range(75.0..98.0)
                    } else {
                        rng.random_range(20.0..65.0)
                    }
                };
                let payload = TelemetryRequest {
                    device_id: device_id.clone(),
                    metric: if seq % 2 == 0 {
                        "temp_c".to_string()
                    } else {
                        "pressure_kpa".to_string()
                    },
                    value,
                    seq: seq as u64,
                };
                let raw = serde_json::to_vec(&payload)
                    .map_err(|e| format!("serialize telemetry: {e}"))?;
                let (st, body) = send_http_json(
                    &mut sender,
                    addr,
                    Method::POST,
                    "/api/v1/telemetry",
                    Some(raw),
                )
                .await?;
                local_http += 1;
                if st != StatusCode::OK {
                    return Err(format!("telemetry returned {st}"));
                }
                let resp: TelemetryResponse = serde_json::from_slice(&body)
                    .map_err(|e| format!("parse telemetry resp: {e}"))?;
                if !resp.accepted {
                    return Err("telemetry response not accepted".to_string());
                }
                local_valid += 1;
                if resp.alert {
                    local_alerts += 1;
                }
            }

            let bad_payload = TelemetryRequest {
                device_id: "INVALID_DEVICE!!".to_string(),
                metric: "temp_c".to_string(),
                value: 42.0,
                seq: 9999,
            };
            let bad_raw = serde_json::to_vec(&bad_payload)
                .map_err(|e| format!("serialize bad telemetry: {e}"))?;
            let (st, body) = send_http_json(
                &mut sender,
                addr,
                Method::POST,
                "/api/v1/telemetry",
                Some(bad_raw),
            )
            .await?;
            local_http += 1;
            if st != StatusCode::BAD_REQUEST {
                return Err(format!("expected 400 for invalid device_id, got {st}"));
            }
            let _err_resp: ErrorResponse = serde_json::from_slice(&body)
                .map_err(|e| format!("parse error resp: {e}"))?;
            local_rejected += 1;

            drop(sender);
            let _ = conn_task.await;
            Ok::<(usize, u64, u64, u64), String>((
                local_http,
                local_valid,
                local_rejected,
                local_alerts,
            ))
        }));
    }

    let mut total_http = 0usize;
    let mut expected_valid = 0u64;
    let mut expected_rejected = 0u64;
    let mut expected_alerts = 0u64;
    for t in client_tasks {
        let (h, v, r, a) = t
            .await
            .map_err(|e| format!("client task join error: {e}"))??;
        total_http += h;
        expected_valid += v;
        expected_rejected += r;
        expected_alerts += a;
    }

    let (mut admin_sender, admin_conn) = open_http1_client(addr).await?;

    let (st, body) = send_http_json(
        &mut admin_sender,
        addr,
        Method::GET,
        "/api/v1/devices?pattern=%5Eplc-",
        None,
    )
    .await?;
    total_http += 1;
    if st != StatusCode::OK {
        return Err(format!("filtered devices returned {st}"));
    }
    let plc_devices: DevicesResponse =
        serde_json::from_slice(&body).map_err(|e| format!("parse filtered devices: {e}"))?;
    let expected_plc = concurrency.div_ceil(2);
    if plc_devices.count != expected_plc {
        return Err(format!(
            "filtered plc devices mismatch: got {}, expected {}",
            plc_devices.count, expected_plc
        ));
    }

    let (st, body) = send_http_json(&mut admin_sender, addr, Method::POST, "/api/v1/flush", None)
        .await?;
    total_http += 1;
    if st != StatusCode::OK {
        return Err(format!("first flush returned {st}"));
    }
    let flush1: FlushResponse =
        serde_json::from_slice(&body).map_err(|e| format!("parse flush1: {e}"))?;

    let (st, body) = send_http_json(&mut admin_sender, addr, Method::POST, "/api/v1/flush", None)
        .await?;
    total_http += 1;
    if st != StatusCode::OK {
        return Err(format!("second flush returned {st}"));
    }
    let flush2: FlushResponse =
        serde_json::from_slice(&body).map_err(|e| format!("parse flush2: {e}"))?;
    if !flush1.persisted || !flush2.persisted || flush2.revision != flush1.revision + 1 {
        return Err("atomic overwrite flush revision check failed".to_string());
    }

    drop(admin_sender);
    let _ = admin_conn.await;

    let _ = shutdown_tx.send(());
    tokio::time::timeout(Duration::from_secs(5), server_task)
        .await
        .map_err(|_| "server graceful shutdown timeout".to_string())?
        .map_err(|e| format!("server task join error: {e}"))?;

    let in_memory_snap = app_state.snapshot.read().clone();
    let reloaded_snap = load_state(&state_path)?
        .ok_or_else(|| "state.json missing after flush".to_string())?;
    if reloaded_snap != in_memory_snap {
        return Err("reloaded state.json does not match in-memory state".to_string());
    }
    if reloaded_snap.total_ingested != expected_valid
        || reloaded_snap.total_rejected != expected_rejected
        || reloaded_snap.alerts_triggered != expected_alerts
        || reloaded_snap.devices.len() != concurrency
    {
        return Err(format!(
            "state counts mismatch: ingested={}/{expected_valid} rejected={}/{expected_rejected} alerts={}/{expected_alerts} devices={}/{concurrency}",
            reloaded_snap.total_ingested,
            reloaded_snap.total_rejected,
            reloaded_snap.alerts_triggered,
            reloaded_snap.devices.len()
        ));
    }

    let restarted = AppState::initialize(reloaded_cfg, state_path.clone())?;
    if *restarted.snapshot.read() != reloaded_snap {
        return Err("restarted AppState did not restore persisted snapshot".to_string());
    }

    Ok(SelfTestReport {
        status: "ok".to_string(),
        concurrency,
        total_http_requests: total_http,
        valid_ingested: reloaded_snap.total_ingested,
        rejected_invalid: reloaded_snap.total_rejected,
        alerts_triggered: reloaded_snap.alerts_triggered,
        devices_total: reloaded_snap.devices.len(),
        devices_plc_filtered: plc_devices.count,
        cpus_num_cpus,
        cpus_physical,
        cpus_std,
        parking_lot_ok: true,
        parking_lot_timed_wait_ms,
        persistence_reload_ok: true,
        state_revision: flush2.revision,
        state_bytes: flush2.bytes,
        elapsed_ms: start.elapsed().as_millis() as u64,
    })
}
