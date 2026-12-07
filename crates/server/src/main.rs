use clap::Parser;
use server::build_router_with_web;
use server::state::AppState;
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(name = "silt-server", about = "Silt & Seal continuous-tick simulation daemon")]
struct Args {
    /// Listen address
    #[arg(long, default_value = "127.0.0.1:7840")]
    bind: String,
    /// World ID
    #[arg(long, default_value = "world1")]
    world_id: String,
    /// Deterministic RNG seed
    #[arg(long, default_value_t = 1001)]
    seed: u64,
    /// Number of starting sovereign actors (2..6)
    #[arg(long, default_value_t = 4)]
    actors: usize,
    /// Number of procedural regions (8..24)
    #[arg(long, default_value_t = 16)]
    regions: usize,
    /// Directory for SQLite database and tokens.json
    #[arg(long, default_value = "./runs")]
    data_dir: PathBuf,
    /// Directory containing static Web Spectator UI assets
    #[arg(long, default_value = "./web")]
    web_dir: PathBuf,
    /// Milliseconds per simulation tick
    #[arg(long, default_value_t = 10000)]
    tick_ms: u64,
    /// Start paused until GM resumes or steps
    #[arg(long, default_value_t = false)]
    paused: bool,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    std::fs::create_dir_all(&args.data_dir)?;
    let db_path = args.data_dir.join(format!("{}.db", args.world_id));
    let tokens_path = args.data_dir.join(format!("{}.tokens.json", args.world_id));

    let cfg = sim_core::LegendsConfig {
        region_count: args.regions,
        actor_count: args.actors,
        ..Default::default()
    };
    let (state, bundle) = AppState::bootstrap_with_legends(
        &args.world_id,
        args.seed,
        cfg,
        Some(&db_path),
        args.tick_ms,
        args.paused,
    )?;

    let tokens_json = serde_json::to_string_pretty(&bundle)?;
    std::fs::write(&tokens_path, tokens_json)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tokens_path, std::fs::Permissions::from_mode(0o600));
    }

    let _clock = state.spawn_clock_loop();
    let app = build_router_with_web(state, Some(args.web_dir.clone()));
    let listener = tokio::net::TcpListener::bind(&args.bind).await?;
    println!(
        "silt-server listening on http://{} | world={} seed={} paused={} tick_ms={}",
        args.bind, args.world_id, args.seed, args.paused, args.tick_ms
    );
    if args.web_dir.exists() {
        println!("web spectator desk: http://{}/", args.bind);
    }
    println!("tokens written to {}", tokens_path.display());

    axum::serve(listener, app).await?;
    Ok(())
}
