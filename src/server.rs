// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Real8:Listings
// SPDX-License-Identifier: Apache-2.0

//! Axum server setup for Real8:Listings - state binding and routes (`DESIGN.md` §4).

use crate::handlers::{self, AppState};
use axum::routing::{get, post};

/// Build the listings service state from the shell core.
pub async fn build_state(core: sentin8::shell::ServiceCore) -> anyhow::Result<AppState> {
    let config = crate::config::ListingsConfig::from_env();
    let workload_registry = match sentin8::auth::workload_registry::WorkloadMap::boot_load(
        "real8:listings",
    )
    .await
    {
        Ok(map) => map,
        Err(error) => {
            tracing::warn!(%error, "listings: workload registry map unavailable at boot - certificate fallback fails closed");
            sentin8::auth::workload_registry::WorkloadMap::boot_load_empty("real8:listings")
        }
    };
    Ok(AppState {
        config: std::sync::Arc::new(config),
        pool: core.pool.clone(),
        policy: core.admin.policy.clone(),
        workload_registry,
    })
}

/// Add listings routes onto the shell router.
pub fn routes(router: axum::Router<AppState>) -> axum::Router<AppState> {
    router
        .route("/v1/health", get(handlers::health))
        .route(
            "/v1/listings",
            get(handlers::list_listings).post(handlers::upsert_listing),
        )
        .route("/v1/listings/{id}", get(handlers::get_listing))
        .route("/v1/listings/search", get(handlers::search_listings))
        .route("/v1/listings/query", post(handlers::query_listings))
        .route("/v1/listings/aggregates", get(handlers::listing_aggregates))
        .route(
            "/v1/agents",
            get(handlers::list_agents).post(handlers::upsert_agent),
        )
        .route(
            "/v1/offices",
            get(handlers::list_offices).post(handlers::upsert_office),
        )
        // Operator surface (SDUI, DESIGN.md §4)
        .route("/v1/admin/ui/{*page}", get(crate::admin_ui::get_admin_ui))
        .route("/v1/admin/overview", get(crate::admin_ui::admin_overview))
        .route(
            "/v1/admin/listings",
            get(crate::admin_ui::admin_listings).post(crate::admin_ui::admin_upsert_listing),
        )
        .route("/v1/admin/agents", get(crate::admin_ui::admin_agents))
        .route("/v1/admin/offices", get(crate::admin_ui::admin_offices))
        .route("/v1/admin/settings", get(crate::admin_ui::admin_settings))
}
