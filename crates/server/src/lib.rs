//! Pocket Chess game server.

pub mod core;
pub mod util;
pub mod ws;

use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;

#[derive(Clone, Debug)]
pub struct Config {
    pub bind: SocketAddr,
    pub db_path: PathBuf,
    /// Trust `X-Forwarded-For` (only when running behind a reverse proxy).
    pub trust_proxy: bool,
}

impl Config {
    /// Reads `POCKET_BIND`, `POCKET_DB`, `POCKET_TRUST_PROXY`.
    pub fn from_env() -> anyhow::Result<Config> {
        let bind = std::env::var("POCKET_BIND")
            .unwrap_or_else(|_| "0.0.0.0:7878".into())
            .parse()?;
        let db_path = std::env::var("POCKET_DB")
            .unwrap_or_else(|_| "pocket-chess.db".into())
            .into();
        let trust_proxy = matches!(
            std::env::var("POCKET_TRUST_PROXY").as_deref(),
            Ok("1" | "true" | "yes")
        );
        Ok(Config {
            bind,
            db_path,
            trust_proxy,
        })
    }
}

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub db: SqlitePool,
    pub core: Arc<tokio::sync::Mutex<core::Core>>,
    pub limits: Arc<Mutex<ws::IpLimits>>,
}

pub async fn open_db(path: &std::path::Path) -> anyhow::Result<SqlitePool> {
    let opts = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        // FULL: a committed move survives power loss, not only a process crash.
        .synchronous(SqliteSynchronous::Full)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(5));
    let pool = SqlitePoolOptions::new()
        .max_connections(4)
        .connect_with(opts)
        .await?;
    sqlx::migrate!("./migrations").run(&pool).await?;
    Ok(pool)
}

async fn health(State(app): State<AppState>) -> (StatusCode, &'static str) {
    match sqlx::query("SELECT 1").execute(&app.db).await {
        Ok(_) => (StatusCode::OK, "ok"),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "database unavailable"),
    }
}

async fn index() -> String {
    format!(
        "Pocket Chess server {}\nWebSocket endpoint: /ws\n",
        env!("CARGO_PKG_VERSION")
    )
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/health", get(health))
        .route("/ws", get(ws::ws_handler))
        .with_state(state)
}

/// A started server (used by `main` and by tests).
pub struct Running {
    pub addr: SocketAddr,
    pub state: AppState,
    shutdown: Option<tokio::sync::oneshot::Sender<()>>,
    task: tokio::task::JoinHandle<()>,
}

impl Running {
    /// Graceful shutdown: stops accepting, closes the database.
    pub async fn stop(mut self) {
        if let Some(s) = self.shutdown.take() {
            let _ = s.send(());
        }
        let _ = self.task.await;
        self.state.db.close().await;
    }
    pub async fn wait(self) {
        let _ = self.task.await;
        self.state.db.close().await;
    }
}

pub async fn start(config: Config) -> anyhow::Result<Running> {
    let db = open_db(&config.db_path).await?;
    let core = core::Core::load(db.clone()).await?;
    let state = AppState {
        config: Arc::new(config.clone()),
        db,
        core: Arc::new(tokio::sync::Mutex::new(core)),
        limits: Arc::new(Mutex::new(ws::IpLimits::default())),
    };
    let listener = TcpListener::bind(config.bind).await?;
    let addr = listener.local_addr()?;

    // Clock sweeper: ends games whose flag fell even if nobody is connected.
    let sweeper_core = state.core.clone();
    let sweeper = tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_millis(250));
        loop {
            tick.tick().await;
            sweeper_core.lock().await.sweep_clocks().await;
        }
    });

    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let app = router(state.clone()).into_make_service_with_connect_info::<SocketAddr>();
    let task = tokio::spawn(async move {
        let shutdown = async move {
            tokio::select! {
                _ = rx => {},
                _ = shutdown_signal() => {},
            }
        };
        if let Err(e) = axum::serve(listener, app)
            .with_graceful_shutdown(shutdown)
            .await
        {
            tracing::error!("server error: {e}");
        }
        sweeper.abort();
    });
    tracing::info!(%addr, "listening");
    Ok(Running {
        addr,
        state,
        shutdown: Some(tx),
        task,
    })
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {},
        _ = term => {},
    }
    tracing::info!("shutdown requested");
}
