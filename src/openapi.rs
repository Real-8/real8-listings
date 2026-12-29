// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Real8:Listings
// SPDX-License-Identifier: Apache-2.0

//! OpenAPI document for Real8:Listings.

use crate::admin_ui;
use crate::handlers;
use utoipa::OpenApi;

/// The listings service's HTTP contract.
#[derive(OpenApi)]
#[openapi(
    paths(
        handlers::health,
        handlers::list_listings,
        handlers::search_listings,
        handlers::query_listings,
        handlers::listing_aggregates,
        handlers::get_listing,
        handlers::upsert_listing,
        handlers::list_agents,
        handlers::upsert_agent,
        handlers::list_offices,
        handlers::upsert_office,
        admin_ui::get_admin_ui,
        admin_ui::admin_overview,
        admin_ui::admin_listings,
        admin_ui::admin_upsert_listing,
        admin_ui::admin_agents,
        admin_ui::admin_offices,
        admin_ui::admin_settings,
    ),
    components(schemas(
        handlers::HealthBuild,
        handlers::ListingView,
        handlers::ListingBody,
        handlers::AgentBody,
        handlers::OfficeBody,
        handlers::IndexRow,
        handlers::QueryResult,
        handlers::AggregateRow,
        handlers::Aggregates,
    )),
    tags(
        (name = "listings", description = "Real8:Listings - normalized listing records"),
        (name = "meta", description = "Liveness"),
        (name = "admin-ui", description = "SDUI admin UI"),
    )
)]
pub struct ListingsOpenApi;
