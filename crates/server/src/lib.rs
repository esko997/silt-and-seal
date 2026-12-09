#![recursion_limit = "256"]

pub mod handlers_actor;
pub mod handlers_siltlang;
pub mod handlers_spectator;
pub mod state;

use axum::routing::{delete, get, post};
use axum::Router;
use state::AppState;
use std::path::PathBuf;
use tower_http::cors::CorsLayer;
use tower_http::services::ServeDir;

pub fn build_router(state: AppState) -> Router {
    build_router_with_web(state, None)
}

pub fn build_router_with_web(state: AppState, web_dir: Option<PathBuf>) -> Router {
    let mut router = Router::new()
        .route("/health", get(|| async { "ok" }))
        // Actor BYOA endpoints (per-actor Bearer token, strictly EpistemicLedger-scoped)
        .route("/v1/actor/status", get(handlers_actor::get_status))
        .route("/v1/actor/brief", get(handlers_actor::get_brief))
        .route("/v1/actor/map", get(handlers_actor::get_map))
        .route("/v1/actor/inspect/{id}", get(handlers_actor::get_inspect))
        .route("/v1/actor/ledger", get(handlers_actor::get_ledger))
        .route("/v1/actor/court", get(handlers_actor::get_court))
        .route("/v1/actor/archives", get(handlers_actor::get_archives).post(handlers_actor::post_archive_write))
        .route("/v1/actor/archives/search", get(handlers_siltlang::get_archive_search))
        .route("/v1/actor/archives/{entry_id}", get(handlers_actor::get_archive_read))
        .route("/v1/actor/exec", post(handlers_siltlang::post_siltlang_exec))
        .route("/v1/actor/agenda", get(handlers_siltlang::get_agenda).post(handlers_siltlang::post_agenda))
        .route("/v1/actor/policies", get(handlers_actor::get_policies).post(handlers_actor::post_policy_set))
        .route("/v1/actor/policies/validate", post(handlers_actor::post_policy_validate))
        .route("/v1/actor/policies/{name}", delete(handlers_actor::delete_policy))
        .route("/v1/actor/orders", post(handlers_actor::post_order))
        .route("/v1/actor/couriers", get(handlers_actor::get_couriers))
        .route("/v1/actor/couriers/{id}", get(handlers_actor::get_courier_read))
        .route("/v1/actor/couriers/send", post(handlers_actor::post_courier_send))
        .route("/v1/actor/thoughts", post(handlers_actor::post_thought))
        .route("/v1/actor/activity", post(handlers_actor::post_activity))
        .route("/v1/actor/schema", get(handlers_actor::get_schema))
        .route("/v1/actor/wait", get(handlers_actor::get_wait))
        .route("/v1/actor/events", get(handlers_actor::ws_actor_events))
        // Spectator & Game Master endpoints (spectator_token / --public-spectator read-only; gm_token full access)
        .route("/v1/spectator/state", get(handlers_spectator::get_state))
        .route("/v1/spectator/world", get(handlers_spectator::get_world_snapshot))
        .route("/v1/spectator/worldmap/overview", get(handlers_spectator::get_worldmap_overview))
        .route("/v1/spectator/worldmap/chunks", get(handlers_spectator::get_worldmap_chunks))
        .route("/v1/spectator/finder", get(handlers_spectator::get_world_finder))
        .route("/v1/spectator/town", get(handlers_spectator::get_town_detail))
        .route("/v1/spectator/workplace", get(handlers_spectator::get_workplace_detail))
        .route("/v1/spectator/tech", get(handlers_spectator::get_tech_overview))
        .route("/v1/spectator/conflict", get(handlers_spectator::get_conflict_overview))
        .route("/v1/spectator/economy", get(handlers_spectator::get_economy_overview))
        .route("/v1/spectator/ascii-map", get(handlers_spectator::get_ascii_map))
        .route("/v1/spectator/ascii-site", get(handlers_spectator::get_ascii_site))
        .route("/v1/spectator/snapshots", get(handlers_spectator::get_snapshots))
        .route("/v1/spectator/epistemic-diff", get(handlers_spectator::get_epistemic_diff))
        .route("/v1/spectator/epistemic-lens", get(handlers_spectator::get_epistemic_lens))
        .route("/v1/spectator/causal-chain", get(handlers_spectator::get_causal_chain))
        .route("/v1/spectator/couriers", get(handlers_spectator::get_all_couriers))
        .route("/v1/spectator/thoughts", get(handlers_spectator::get_thoughts))
        .route("/v1/spectator/chronicle", get(handlers_spectator::get_chronicle))
        .route("/v1/spectator/chronicles", get(handlers_spectator::get_chronicle_dispatches))
        .route("/v1/spectator/chronicle-export", get(handlers_spectator::get_chronicle_export))
        .route("/v1/spectator/siltlang-library", get(handlers_spectator::get_siltlang_library))
        .route("/v1/spectator/stream", get(handlers_spectator::ws_spectator_stream))
        .route("/v1/gm/clock", post(handlers_spectator::post_gm_clock))
        .route("/v1/gm/inject", post(handlers_spectator::post_gm_inject))
        .route("/v1/gm/chronicles", post(handlers_spectator::post_gm_chronicle_dispatch))
        .route("/v1/gm/petition", post(handlers_spectator::post_gm_petition))
        .layer(CorsLayer::permissive())
        .with_state(state);

    if let Some(dir) = web_dir {
        if dir.exists() {
            router = router.fallback_service(ServeDir::new(dir));
        }
    }
    router
}
