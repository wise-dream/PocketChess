use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("pocket-chess-server {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "pocket-chess-server {}\n\nEnvironment:\n  POCKET_BIND         listen address (default 0.0.0.0:7878)\n  POCKET_DB           SQLite file (default pocket-chess.db)\n  POCKET_TRUST_PROXY  trust X-Forwarded-For (default false)\n  RUST_LOG            log filter (default info)",
            env!("CARGO_PKG_VERSION")
        );
        return Ok(());
    }
    if args.iter().any(|a| a == "--healthcheck") {
        // Used by the Docker HEALTHCHECK (the image has no curl).
        let cfg = server::Config::from_env()?;
        let port = cfg.bind.port();
        let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port)).await?;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        s.write_all(b"GET /health HTTP/1.0\r\nHost: localhost\r\n\r\n")
            .await?;
        let mut buf = String::new();
        s.read_to_string(&mut buf).await?;
        if buf.starts_with("HTTP/1.0 200") || buf.starts_with("HTTP/1.1 200") {
            return Ok(());
        }
        anyhow::bail!("unhealthy: {}", buf.lines().next().unwrap_or(""));
    }
    let cfg = server::Config::from_env()?;
    tracing::info!(db = %cfg.db_path.display(), "starting Pocket Chess server {}", env!("CARGO_PKG_VERSION"));
    let running = server::start(cfg).await?;
    running.wait().await;
    Ok(())
}
