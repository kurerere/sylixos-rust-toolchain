mod config;
mod selftest;
mod service;

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use clap::Parser;
use tokio::net::TcpListener;
use tracing::{error, info, Level};

use crate::config::load_or_create_config;
use crate::service::{build_router, AppState};

#[derive(Parser, Debug)]
#[command(
    name = "realworld-app",
    version = "0.1.0",
    about = "SylixOS industrial edge telemetry HTTP/JSON gateway"
)]
struct Cli {
    #[arg(long, default_value = "127.0.0.1:8080")]
    bind: String,

    #[arg(long)]
    data_dir: Option<PathBuf>,

    #[arg(long)]
    workers: Option<usize>,

    #[arg(long, default_value = "warn")]
    log_level: String,

    #[arg(long)]
    self_test: bool,

    #[arg(long, default_value_t = 8)]
    concurrency: usize,

    #[arg(long, default_value_t = 8)]
    requests_per_client: usize,

    #[arg(long)]
    keep_state: bool,
}

fn parse_log_level(s: &str) -> Level {
    match s.to_ascii_lowercase().as_str() {
        "trace" => Level::TRACE,
        "debug" => Level::DEBUG,
        "info" => Level::INFO,
        "warn" | "warning" => Level::WARN,
        "error" => Level::ERROR,
        _ => Level::WARN,
    }
}

fn init_tracing(level: Level) {
    let _ = tracing_subscriber::fmt()
        .with_max_level(level)
        .with_ansi(false)
        .with_target(false)
        .with_writer(std::io::stderr)
        .try_init();
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    init_tracing(parse_log_level(&cli.log_level));

    let worker_threads = cli
        .workers
        .unwrap_or_else(|| num_cpus::get().clamp(2, 4))
        .max(1);

    let rt = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(worker_threads)
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("failed to build tokio runtime: {e}");
            return ExitCode::FAILURE;
        }
    };

    let code = if cli.self_test {
        match rt.block_on(selftest::run_self_test(
            cli.data_dir,
            cli.concurrency.max(1),
            cli.requests_per_client.max(1),
            cli.keep_state,
        )) {
            Ok(report) => match serde_json::to_string_pretty(&report) {
                Ok(out) => {
                    println!("{out}");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("failed to serialize report: {e}");
                    ExitCode::FAILURE
                }
            },
            Err(err) => {
                error!(error = %err, "self-test failed");
                eprintln!("self-test failed: {err}");
                ExitCode::FAILURE
            }
        }
    } else {
        let data_dir = cli
            .data_dir
            .unwrap_or_else(|| std::env::temp_dir().join("realworld-app-data"));
        match rt.block_on(run_server(cli.bind, data_dir)) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                error!(error = %err, "server failed");
                eprintln!("server failed: {err}");
                ExitCode::FAILURE
            }
        }
    };

    rt.shutdown_timeout(Duration::from_secs(5));
    code
}

async fn run_server(bind: String, data_dir: PathBuf) -> Result<(), String> {
    let cfg_path = data_dir.join("config.json");
    let state_path = data_dir.join("state.json");
    let cfg = load_or_create_config(&cfg_path)?;
    let state = AppState::initialize(cfg, state_path)?;
    let router = build_router(state);

    let listener = TcpListener::bind(&bind)
        .await
        .map_err(|e| format!("bind {bind} failed: {e}"))?;
    let local_addr = listener
        .local_addr()
        .map_err(|e| format!("local_addr failed: {e}"))?;
    info!(%local_addr, data_dir = %data_dir.display(), "gateway listening");

    axum::serve(listener, router)
        .await
        .map_err(|e| format!("serve error: {e}"))
}
