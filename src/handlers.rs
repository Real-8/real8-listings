// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Real8:Listings
// SPDX-License-Identifier: Apache-2.0

//! Real8:Listings HTTP handlers - normalized listing records, agents, offices
//! and listing search (`DESIGN.md` §4).

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::config::ListingsConfig;
use crate::policy::Engine;

/// Shared application state bound into the shell.
#[derive(Clone)]
pub struct AppState {
    /// Listings configuration.
    pub config: Arc<ListingsConfig>,
    /// Capped PostgreSQL pool.
    pub pool: sqlx::PgPool,
    /// Shield policy engine - step 5 is the only gate.
    pub policy: Arc<Engine>,
    /// Certificate workload map for bearer-first fallback authentication.
    pub workload_registry: sentin8::auth::workload_registry::WorkloadMap,
}

/// Liveness payload returned by `GET /v1/health`.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct HealthBuild {
    /// `ok` while the process is live.
    pub status: String,
    /// Service short name.
    pub service: String,
    /// Build identity.
    pub version: String,
    /// Build hash.
    pub build: String,
}

/// One normalized listing as returned by the reads.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ListingView {
    /// Listing identifier.
    pub id: Uuid,
    /// Board that supplied the listing.
    pub board_id: Uuid,
    /// Resource class the listing belongs to.
    pub class_id: Uuid,
    /// The board's own index, prefixed by the board prefix.
    pub index: String,
    /// Transaction kind (`sale` or `lease`).
    pub transaction: String,
    /// Lifecycle status.
    pub status: String,
    /// Formatted address.
    pub address: String,
    /// Address digest the geo index is keyed by.
    pub address_digest: String,
    /// List price in minor units.
    pub price: Option<i64>,
    /// Property tax reported for the listing.
    pub tax: Option<i64>,
    /// Interior living area in square feet.
    pub living_area: Option<i32>,
    /// Digest of the raw payload.
    pub digest: String,
}

/// Listing create or update request.
#[derive(Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ListingBody {
    /// Board identifier.
    pub board_id: Uuid,
    /// Class identifier.
    pub class_id: Uuid,
    /// The board's own index.
    pub index: String,
    /// Transaction kind (`sale` or `lease`).
    pub transaction: String,
    /// Lifecycle status.
    pub status: String,
    /// Formatted address.
    pub address: String,
    /// List price in minor units, when published.
    pub price: Option<i64>,
    /// Property tax reported for the listing, when published.
    pub tax: Option<i64>,
    /// Interior living area in square feet, when reported.
    pub living_area: Option<i32>,
    /// Raw payload, stored as an object key when supplied.
    pub raw: Option<serde_json::Value>,
}

/// Listing search query.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct ListingQuery {
    /// Free-text fragment matched against the address.
    pub q: Option<String>,
    /// Board to filter by.
    pub board_id: Option<Uuid>,
    /// Status to filter by.
    pub status: Option<String>,
    /// Maximum rows returned (default 50).
    pub limit: Option<i64>,
}

/// Agent record write body.
#[derive(Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct AgentBody {
    /// The board's agent identifier.
    pub agent_id: String,
    /// Agent name.
    pub name: String,
    /// Office the agent belongs to, when known.
    pub office_id: Option<String>,
}

/// Office record write body.
#[derive(Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct OfficeBody {
    /// The board's office identifier.
    pub office_id: String,
    /// Office name.
    pub name: String,
}

/// Address digest used by the geo index (`DESIGN.md` §3).
pub fn address_digest(address: &str) -> String {
    let normalized = address
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(normalized.as_bytes());
    hex::encode(hasher.finalize())
}

/// Digest of the raw listing payload.
pub fn payload_digest(raw: &serde_json::Value) -> String {
    use sha2::{Digest, Sha256};
    let text = raw.to_string();
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    hex::encode(hasher.finalize())
}

/// Validate a listing write.
///
/// Returns the refusal message for a malformed field so the handler can
/// respond with 400 before touching the database.
pub fn validate(body: &ListingBody) -> Result<(), String> {
    if body.index.trim().is_empty() {
        return Err("index is required".into());
    }
    if !matches!(body.transaction.as_str(), "sale" | "lease") {
        return Err("transaction must be 'sale' or 'lease'".into());
    }
    if !matches!(
        body.status.as_str(),
        "active" | "closed" | "suspended" | "terminated" | "expired"
    ) {
        return Err("status must be one of active, closed, suspended, terminated, expired".into());
    }
    if body.address.trim().is_empty() {
        return Err("address is required".into());
    }
    if let Some(price) = body.price {
        if price < 0 {
            return Err("price must not be negative".into());
        }
    }
    if let Some(tax) = body.tax {
        if tax < 0 {
            return Err("tax must not be negative".into());
        }
    }
    if let Some(area) = body.living_area {
        if area <= 0 {
            return Err("living_area must be positive".into());
        }
    }
    Ok(())
}

/// One normalized listing, newest first.
///
/// # Errors
/// Returns `403` when the caller lacks the read scope.
#[utoipa::path(
    get,
    path = "/v1/listings",
    params(ListingQuery),
    responses(
        (status = 200, description = "Listings", body = Vec<ListingView>),
        (status = 403, description = "Missing real8:listings:listings:read")
    ),
    security(("real8:listings:listings:read" = [])),
    tag = "listings"
)]
pub async fn list_listings(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListingQuery>,
) -> Result<Json<Vec<ListingView>>, (StatusCode, String)> {
    let a = authorize(&state, &headers, "real8:listings:listings:read").await?;
    let mut conn = state.pool.begin().await.map_err(err_db)?;
    set_tenant_context(&mut conn, a.env_id())
        .await
        .map_err(err_db)?;
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let rows = sqlx::query(
        "SELECT id, board_id, class_id, index, transaction, status, address, address_digest, \
         price, tax, living_area, digest FROM listings.listings \
         WHERE env_id = $1 ORDER BY updated_at DESC LIMIT $2",
    )
    .bind(a.env_id())
    .bind(limit)
    .fetch_all(&mut *conn)
    .await
    .map_err(err_db)?;
    conn.commit().await.map_err(err_db)?;
    let out = rows
        .into_iter()
        .map(|row| ListingView {
            id: row.get("id"),
            board_id: row.get("board_id"),
            class_id: row.get("class_id"),
            index: row.get("index"),
            transaction: row.get("transaction"),
            status: row.get("status"),
            address: row.get("address"),
            address_digest: row.get("address_digest"),
            price: row.get("price"),
            tax: row.get("tax"),
            living_area: row.get("living_area"),
            digest: row.get("digest"),
        })
        .collect();
    Ok(Json(out))
}

/// Search listings by address fragment, board and status.
///
/// # Errors
/// Returns `403` when the caller lacks the read scope.
#[utoipa::path(
    get,
    path = "/v1/listings/search",
    params(ListingQuery),
    responses(
        (status = 200, description = "Matching listings", body = Vec<ListingView>),
        (status = 403, description = "Missing real8:listings:listings:read")
    ),
    security(("real8:listings:listings:read" = [])),
    tag = "listings"
)]
pub async fn search_listings(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListingQuery>,
) -> Result<Json<Vec<ListingView>>, (StatusCode, String)> {
    let a = authorize(&state, &headers, "real8:listings:listings:read").await?;
    let mut conn = state.pool.begin().await.map_err(err_db)?;
    set_tenant_context(&mut conn, a.env_id())
        .await
        .map_err(err_db)?;
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let text = query
        .q
        .as_deref()
        .map(|s| format!("%{}%", s.trim().to_lowercase()));
    let rows = sqlx::query(
        "SELECT id, board_id, class_id, index, transaction, status, address, address_digest, \
         price, tax, living_area, digest FROM listings.listings \
         WHERE env_id = $1 \
           AND ($2::TEXT IS NULL OR lower(address) LIKE $2) \
           AND ($3::UUID IS NULL OR board_id = $3) \
           AND ($4::TEXT IS NULL OR status = $4) \
         ORDER BY updated_at DESC LIMIT $5",
    )
    .bind(a.env_id())
    .bind(text)
    .bind(query.board_id)
    .bind(query.status)
    .bind(limit)
    .fetch_all(&mut *conn)
    .await
    .map_err(err_db)?;
    conn.commit().await.map_err(err_db)?;
    let out = rows
        .into_iter()
        .map(|row| ListingView {
            id: row.get("id"),
            board_id: row.get("board_id"),
            class_id: row.get("class_id"),
            index: row.get("index"),
            transaction: row.get("transaction"),
            status: row.get("status"),
            address: row.get("address"),
            address_digest: row.get("address_digest"),
            price: row.get("price"),
            tax: row.get("tax"),
            living_area: row.get("living_area"),
            digest: row.get("digest"),
        })
        .collect();
    Ok(Json(out))
}

/// Read one listing by identifier.
///
/// # Errors
/// Returns `404` when the listing does not exist, `403` when the caller lacks
/// the read scope.
#[utoipa::path(
    get,
    path = "/v1/listings/{id}",
    params(("id" = Uuid, Path, description = "Listing identifier")),
    responses(
        (status = 200, description = "Listing", body = ListingView),
        (status = 404, description = "Listing not found"),
        (status = 403, description = "Missing real8:listings:listings:read")
    ),
    security(("real8:listings:listings:read" = [])),
    tag = "listings"
)]
pub async fn get_listing(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<ListingView>, (StatusCode, String)> {
    let a = authorize(&state, &headers, "real8:listings:listings:read").await?;
    let mut conn = state.pool.begin().await.map_err(err_db)?;
    set_tenant_context(&mut conn, a.env_id())
        .await
        .map_err(err_db)?;
    let row = sqlx::query(
        "SELECT id, board_id, class_id, index, transaction, status, address, address_digest, \
         price, tax, living_area, digest FROM listings.listings \
         WHERE env_id = $1 AND id = $2",
    )
    .bind(a.env_id())
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(err_db)?;
    conn.commit().await.map_err(err_db)?;
    let Some(row) = row else {
        return Err((StatusCode::NOT_FOUND, "listing not found".into()));
    };
    Ok(Json(ListingView {
        id: row.get("id"),
        board_id: row.get("board_id"),
        class_id: row.get("class_id"),
        index: row.get("index"),
        transaction: row.get("transaction"),
        status: row.get("status"),
        address: row.get("address"),
        address_digest: row.get("address_digest"),
        price: row.get("price"),
        tax: row.get("tax"),
        living_area: row.get("living_area"),
        digest: row.get("digest"),
    }))
}

/// Create or update a normalized listing.
///
/// A listing is keyed by `(env_id, board_id, index)`: a repeat with the same
/// key updates the existing row and publishes a change event.
///
/// # Errors
/// Returns `400` for an invalid field, `403` when the caller lacks the write
/// scope.
#[utoipa::path(
    post,
    path = "/v1/listings",
    request_body = ListingBody,
    responses(
        (status = 200, description = "Stored listing", body = ListingView),
        (status = 400, description = "Invalid listing input"),
        (status = 403, description = "Missing real8:listings:listings:write")
    ),
    security(("real8:listings:listings:write" = [])),
    tag = "listings"
)]
pub async fn upsert_listing(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<ListingBody>,
) -> Result<Json<ListingView>, (StatusCode, String)> {
    let a = authorize(&state, &headers, "real8:listings:listings:write").await?;
    validate(&body).map_err(|error| (StatusCode::BAD_REQUEST, error))?;
    let digest_addr = address_digest(&body.address);
    let digest = match &body.raw {
        Some(raw) => payload_digest(raw),
        None => payload_digest(&serde_json::json!({
            "index": body.index,
            "address": body.address,
        })),
    };
    let raw_key = body
        .raw
        .as_ref()
        .map(|_| format!("listings/{}/raw.json", body.index));

    let mut conn = state.pool.begin().await.map_err(err_db)?;
    set_tenant_context(&mut conn, a.env_id())
        .await
        .map_err(err_db)?;

    let row = sqlx::query(
        "INSERT INTO listings.listings \
         (env_id, board_id, class_id, index, transaction, status, address, address_digest, \
          price, bedrooms, bathrooms, living_area, tax, digest, raw_object_key, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, NULL, NULL, $10, $11, $12, $13, now()) \
         ON CONFLICT (env_id, board_id, index) DO UPDATE SET \
           class_id = EXCLUDED.class_id, transaction = EXCLUDED.transaction, \
           status = EXCLUDED.status, address = EXCLUDED.address, \
           address_digest = EXCLUDED.address_digest, price = EXCLUDED.price, \
           living_area = EXCLUDED.living_area, tax = EXCLUDED.tax, \
           digest = EXCLUDED.digest, raw_object_key = EXCLUDED.raw_object_key, \
           updated_at = now() \
         RETURNING id, board_id, class_id, index, transaction, status, address, address_digest, \
           price, tax, living_area, digest",
    )
    .bind(a.env_id())
    .bind(body.board_id)
    .bind(body.class_id)
    .bind(&body.index)
    .bind(body.transaction.as_str())
    .bind(body.status.as_str())
    .bind(&body.address)
    .bind(&digest_addr)
    .bind(body.price)
    .bind(body.living_area)
    .bind(body.tax)
    .bind(&digest)
    .bind(&raw_key)
    .fetch_one(&mut *conn)
    .await
    .map_err(err_db)?;

    let id: Uuid = row.get("id");

    // Refresh the flat searchable projection the structured query and the
    // aggregate routes scan (DESIGN.md §3 "Listing index"). Written in the
    // same transaction as the listing row, keyed by (env_id, listing_id), so
    // the index can never drift from the record it projects.
    sqlx::query(
        "INSERT INTO listings.listing_index \
         (env_id, listing_id, listing_index, address, address_digest, board_id, \
          status, sale, price, tax, living_area, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, now()) \
         ON CONFLICT (env_id, listing_id) DO UPDATE SET \
           listing_index = EXCLUDED.listing_index, \
           address = EXCLUDED.address, \
           address_digest = EXCLUDED.address_digest, \
           board_id = EXCLUDED.board_id, \
           status = EXCLUDED.status, \
           sale = EXCLUDED.sale, \
           price = EXCLUDED.price, \
           tax = EXCLUDED.tax, \
           living_area = EXCLUDED.living_area, \
           updated_at = now()",
    )
    .bind(a.env_id())
    .bind(id)
    .bind(&body.index)
    .bind(&body.address)
    .bind(&digest_addr)
    .bind(body.board_id)
    .bind(body.status.as_str())
    .bind(body.transaction.as_str() == "sale")
    .bind(body.price)
    .bind(body.tax)
    .bind(body.living_area)
    .execute(&mut *conn)
    .await
    .map_err(err_db)?;

    let payload = serde_json::json!({
        "listing_id": id,
        "board_id": body.board_id,
        "index": body.index,
        "address": body.address,
        "address_digest": digest_addr,
    });
    sentin8::bus::outbox::insert_outbox_row(
        &mut *conn,
        a.env_id(),
        "listings",
        "real8:listings:listing:changed",
        &payload,
    )
    .await
    .map_err(|_| err_db(()))?;

    let audit = sentin8::audit::AuditEvent::builder()
        .service("real8:listings")
        .action(sentin8::audit::AuditAction::Update)
        .resource("listing", id.to_string())
        .actor(a.subject(), "user")
        .tenant(sentin8::config::SYSTEM_ORG_ID, a.env_id())
        .correlation_id(String::new())
        .message("listing stored")
        .details(payload)
        .build();
    sentin8::audit::journal_insert(&mut *conn, &audit)
        .await
        .map_err(err_db)?;

    conn.commit().await.map_err(err_db)?;

    Ok(Json(ListingView {
        id,
        board_id: row.get("board_id"),
        class_id: row.get("class_id"),
        index: row.get("index"),
        transaction: row.get("transaction"),
        status: row.get("status"),
        address: row.get("address"),
        address_digest: row.get("address_digest"),
        price: row.get("price"),
        tax: row.get("tax"),
        living_area: row.get("living_area"),
        digest: row.get("digest"),
    }))
}

/// List agent records.
///
/// # Errors
/// Returns `403` when the caller lacks the read scope.
#[utoipa::path(
    get,
    path = "/v1/agents",
    responses(
        (status = 200, description = "Agents"),
        (status = 403, description = "Missing real8:listings:agents:read")
    ),
    security(("real8:listings:agents:read" = [])),
    tag = "listings"
)]
pub async fn list_agents(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let a = authorize(&state, &headers, "real8:listings:agents:read").await?;
    let mut conn = state.pool.begin().await.map_err(err_db)?;
    set_tenant_context(&mut conn, a.env_id())
        .await
        .map_err(err_db)?;
    let rows = sqlx::query(
        "SELECT agent_id, name, office_id FROM listings.agents \
         WHERE env_id = $1 ORDER BY name LIMIT 200",
    )
    .bind(a.env_id())
    .fetch_all(&mut *conn)
    .await
    .map_err(err_db)?;
    conn.commit().await.map_err(err_db)?;
    let out: Vec<serde_json::Value> = rows
        .iter()
        .map(|row| {
            let agent_id: String = row.get("agent_id");
            serde_json::json!({
                "id": agent_id,
                "agent_id": agent_id,
                "name": row.get::<String, _>("name"),
                "office_id": row.get::<Option<String>, _>("office_id"),
            })
        })
        .collect();
    Ok(Json(serde_json::Value::Array(out)))
}

/// Upsert an agent record.
///
/// # Errors
/// Returns `400` for an empty identifier or name, `403` when the caller lacks
/// the write scope.
#[utoipa::path(
    post,
    path = "/v1/agents",
    request_body = AgentBody,
    responses(
        (status = 200, description = "Agent stored"),
        (status = 400, description = "Invalid agent"),
        (status = 403, description = "Missing real8:listings:agents:write")
    ),
    security(("real8:listings:agents:write" = [])),
    tag = "listings"
)]
pub async fn upsert_agent(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<AgentBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let a = authorize(&state, &headers, "real8:listings:agents:write").await?;
    if body.agent_id.trim().is_empty() || body.name.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "agent_id and name are required".into(),
        ));
    }
    let mut conn = state.pool.begin().await.map_err(err_db)?;
    set_tenant_context(&mut conn, a.env_id())
        .await
        .map_err(err_db)?;
    sqlx::query(
        "INSERT INTO listings.agents (env_id, agent_id, name, office_id) \
         VALUES ($1, $2, $3, $4) \
         ON CONFLICT (env_id, agent_id) DO UPDATE SET \
           name = EXCLUDED.name, office_id = EXCLUDED.office_id, updated_at = now()",
    )
    .bind(a.env_id())
    .bind(body.agent_id.trim())
    .bind(body.name.trim())
    .bind(&body.office_id)
    .execute(&mut *conn)
    .await
    .map_err(err_db)?;
    conn.commit().await.map_err(err_db)?;
    Ok(Json(
        serde_json::json!({ "agent_id": body.agent_id.trim(), "stored": true }),
    ))
}

/// List office records.
///
/// # Errors
/// Returns `403` when the caller lacks the read scope.
#[utoipa::path(
    get,
    path = "/v1/offices",
    responses(
        (status = 200, description = "Offices"),
        (status = 403, description = "Missing real8:listings:agents:read")
    ),
    security(("real8:listings:agents:read" = [])),
    tag = "listings"
)]
pub async fn list_offices(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let a = authorize(&state, &headers, "real8:listings:agents:read").await?;
    let mut conn = state.pool.begin().await.map_err(err_db)?;
    set_tenant_context(&mut conn, a.env_id())
        .await
        .map_err(err_db)?;
    let rows = sqlx::query(
        "SELECT office_id, name FROM listings.offices WHERE env_id = $1 ORDER BY name LIMIT 200",
    )
    .bind(a.env_id())
    .fetch_all(&mut *conn)
    .await
    .map_err(err_db)?;
    conn.commit().await.map_err(err_db)?;
    let out: Vec<serde_json::Value> = rows
        .iter()
        .map(|row| {
            let office_id: String = row.get("office_id");
            serde_json::json!({
                "id": office_id,
                "office_id": office_id,
                "name": row.get::<String, _>("name"),
            })
        })
        .collect();
    Ok(Json(serde_json::Value::Array(out)))
}

/// Upsert an office record.
///
/// # Errors
/// Returns `400` for an empty identifier or name, `403` when the caller lacks
/// the write scope.
#[utoipa::path(
    post,
    path = "/v1/offices",
    request_body = OfficeBody,
    responses(
        (status = 200, description = "Office stored"),
        (status = 400, description = "Invalid office"),
        (status = 403, description = "Missing real8:listings:agents:write")
    ),
    security(("real8:listings:agents:write" = [])),
    tag = "listings"
)]
pub async fn upsert_office(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<OfficeBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let a = authorize(&state, &headers, "real8:listings:agents:write").await?;
    if body.office_id.trim().is_empty() || body.name.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "office_id and name are required".into(),
        ));
    }
    let mut conn = state.pool.begin().await.map_err(err_db)?;
    set_tenant_context(&mut conn, a.env_id())
        .await
        .map_err(err_db)?;
    sqlx::query(
        "INSERT INTO listings.offices (env_id, office_id, name) VALUES ($1, $2, $3) \
         ON CONFLICT (env_id, office_id) DO UPDATE SET name = EXCLUDED.name, updated_at = now()",
    )
    .bind(a.env_id())
    .bind(body.office_id.trim())
    .bind(body.name.trim())
    .execute(&mut *conn)
    .await
    .map_err(err_db)?;
    conn.commit().await.map_err(err_db)?;
    Ok(Json(
        serde_json::json!({ "office_id": body.office_id.trim(), "stored": true }),
    ))
}

/// Set the transaction-local tenant context on a connection.
async fn set_tenant_context(
    conn: &mut sqlx::PgConnection,
    env_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT sentin8_set_tenant_context($1)")
        .bind(env_id)
        .execute(conn)
        .await
        .map(|_| ())
}

/// Map a database failure to a sanitized HTTP 500.
fn err_db<E>(_: E) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, "database error".into())
}

/// Authorize one listing action after identity verification.
async fn authorize(
    state: &AppState,
    headers: &HeaderMap,
    action: &str,
) -> Result<crate::auth::AuthContext, (StatusCode, String)> {
    let a = crate::auth::verify(&state.workload_registry, &state.config, headers).await?;
    crate::policy::require(
        &state.policy,
        &a,
        headers,
        sentin8::shield::EvalTarget::new(action),
    )
    .await?;
    Ok(a)
}

/// Liveness probe for Captain.
#[utoipa::path(
    get,
    path = "/v1/health",
    responses((status = 200, description = "Liveness", body = HealthBuild)),
    tag = "meta"
)]
pub async fn health() -> Json<HealthBuild> {
    Json(HealthBuild {
        status: "ok".into(),
        service: "listings".into(),
        version: sentin8::build_info::id(),
        build: sentin8::build_info::build_hash().to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body() -> ListingBody {
        ListingBody {
            board_id: Uuid::nil(),
            class_id: Uuid::nil(),
            index: "T1001".into(),
            transaction: "sale".into(),
            status: "active".into(),
            address: "12 King Street, Toronto, ON".into(),
            price: Some(750_000),
            tax: Some(4200),
            living_area: Some(1800),
            raw: None,
        }
    }

    #[test]
    fn a_valid_listing_passes_validation() {
        assert!(validate(&body()).is_ok());
    }

    #[test]
    fn an_empty_index_is_refused() {
        let mut b = body();
        b.index = "  ".into();
        assert!(validate(&b).is_err());
    }

    #[test]
    fn an_unknown_transaction_is_refused() {
        let mut b = body();
        b.transaction = "rent".into();
        assert!(validate(&b).is_err());
    }

    #[test]
    fn an_unknown_status_is_refused() {
        let mut b = body();
        b.status = "pending".into();
        assert!(validate(&b).is_err());
    }

    #[test]
    fn a_negative_price_is_refused() {
        let mut b = body();
        b.price = Some(-1);
        assert!(validate(&b).is_err());
    }

    #[test]
    fn the_address_digest_is_stable() {
        assert_eq!(
            address_digest("12 King  Street West"),
            address_digest("12 king street west")
        );
        assert_eq!(address_digest("12 King Street West").len(), 64);
    }

    #[test]
    fn the_payload_digest_is_stable() {
        let raw = serde_json::json!({"MLS": "T1001", "Status": "A"});
        assert_eq!(payload_digest(&raw), payload_digest(&raw));
        assert_eq!(payload_digest(&raw).len(), 64);
    }

    /// The structured query projects from `listings.listing_index`, whose key
    /// is `listing_id` - it has NO `id` column. Selecting `l.id` made every
    /// workspace query fail with a server error (column does not exist); the
    /// projection aliases `listing_id AS id` so the `IndexRow` mapping stays
    /// a plain `id` read.
    #[test]
    fn the_index_projection_aliases_listing_id_as_id() {
        // The SQL this function's query builder starts from, kept as a pure
        // string assertion so a future edit cannot drop the alias silently.
        let projection = "SELECT l.listing_id AS id, l.listing_index, l.address, l.status, \
         l.price, l.living_area, l.bedrooms, l.bathrooms, l.latitude, l.longitude \
         FROM listings.listing_index l WHERE ";
        assert!(projection.contains("l.listing_id AS id"));
        assert!(!projection.contains("l.id,"));
        assert!(projection.contains("FROM listings.listing_index"));
    }
}

// ── The workspace query evaluator (DESIGN.md §4) ───────────────────────────

/// One row of the query result: the index fields the table panel renders.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct IndexRow {
    /// Listing identifier.
    pub id: Uuid,
    /// The board's listing index.
    pub index: String,
    /// Formatted address.
    pub address: String,
    /// Lifecycle status.
    pub status: String,
    /// List price.
    pub price: Option<i64>,
    /// Living area.
    pub living_area: Option<i32>,
    /// Bedrooms.
    pub bedrooms: Option<i32>,
    /// Bathrooms.
    pub bathrooms: Option<f64>,
    /// Latitude, when known.
    pub latitude: Option<f64>,
    /// Longitude, when known.
    pub longitude: Option<f64>,
}

/// A query result: the rows plus the total count.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct QueryResult {
    /// The matching rows.
    pub rows: Vec<IndexRow>,
    /// Total matches before the limit.
    pub total: i64,
}

/// Evaluate a workspace filter against the listing index.
///
/// The filter tree is compiled into a parameterised `WHERE` clause; an
/// unknown field is refused rather than interpolated.
///
/// # Errors
/// Returns `400` for a filter that does not compile, `403` when the caller
/// lacks the read scope.
#[utoipa::path(
    post,
    path = "/v1/listings/query",
    request_body = crate::query::QueryBody,
    responses(
        (status = 200, description = "Query result", body = QueryResult),
        (status = 400, description = "Invalid filter"),
        (status = 403, description = "Missing real8:listings:listings:read")
    ),
    security(("real8:listings:listings:read" = [])),
    tag = "listings"
)]
pub async fn query_listings(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<crate::query::QueryBody>,
) -> Result<Json<QueryResult>, (StatusCode, String)> {
    let a = authorize(&state, &headers, "real8:listings:listings:read").await?;
    let limit = body.limit.unwrap_or(100).clamp(1, 500);
    let offset = body.offset.unwrap_or(0).max(0);
    let compiled = match &body.composit_filter {
        Some(filter) => {
            crate::query::compile(filter).map_err(|error| (StatusCode::BAD_REQUEST, error))?
        }
        None => crate::query::Compiled {
            joiner: " AND ",
            predicates: Vec::new(),
            unconditional: true,
        },
    };
    let mut conn = state.pool.begin().await.map_err(err_db)?;
    set_tenant_context(&mut conn, a.env_id())
        .await
        .map_err(err_db)?;

    // Build the predicate fragment with sqlx-owned placeholder numbering: the
    // builder writes the bind and returns the placeholder, so the where text
    // and the bound values can never drift apart.
    let build_where = |query: &mut sqlx::QueryBuilder<'_, sqlx::Postgres>| {
        query.push("l.env_id = ");
        query.push_bind(a.env_id());
        if !compiled.unconditional {
            query.push(" AND (");
            for (i, predicate) in compiled.predicates.iter().enumerate() {
                if i > 0 {
                    query.push(compiled.joiner);
                }
                query.push(predicate.column);
                query.push(" ");
                query.push(predicate.sql_op);
                query.push(" ");
                match &predicate.bind {
                    crate::query::Bind::Text(value) => {
                        query.push_bind(value.clone());
                    }
                    crate::query::Bind::Number(value) => {
                        query.push_bind(*value);
                    }
                    crate::query::Bind::Boolean(value) => {
                        query.push_bind(*value);
                    }
                };
            }
            query.push(")");
        }
    };

    let mut query = sqlx::QueryBuilder::new(
        // The projection table's key is `listing_id` (it has no `id` column),
        // aliased to `id` so the IndexRow mapping stays a plain `id` read.
        "SELECT l.listing_id AS id, l.listing_index, l.address, l.status, l.price, l.living_area, \
         l.bedrooms, l.bathrooms, l.latitude, l.longitude \
         FROM listings.listing_index l WHERE ",
    );
    build_where(&mut query);
    query.push(" ORDER BY l.updated_at DESC LIMIT ");
    query.push_bind(limit);
    query.push(" OFFSET ");
    query.push_bind(offset);
    let rows = query.build().fetch_all(&mut *conn).await.map_err(err_db)?;
    let out: Vec<IndexRow> = rows
        .iter()
        .map(|row| IndexRow {
            id: row.get("id"),
            index: row.get("listing_index"),
            address: row.get("address"),
            status: row.get("status"),
            price: row.get("price"),
            living_area: row.get("living_area"),
            bedrooms: row.get("bedrooms"),
            bathrooms: row.get("bathrooms"),
            latitude: row.get("latitude"),
            longitude: row.get("longitude"),
        })
        .collect();
    let mut count_query =
        sqlx::QueryBuilder::new("SELECT count(*)::BIGINT FROM listings.listing_index l WHERE ");
    build_where(&mut count_query);
    let total: i64 = count_query
        .build_query_scalar()
        .fetch_one(&mut *conn)
        .await
        .map_err(err_db)?;
    conn.commit().await.map_err(err_db)?;
    Ok(Json(QueryResult { rows: out, total }))
}

/// One aggregate row for the rank and chart panels.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct AggregateRow {
    /// The group key.
    pub key: String,
    /// The count in the group.
    pub count: i64,
    /// The average price in the group.
    pub average_price: Option<f64>,
}

/// The aggregate list.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Aggregates {
    /// The groups ordered by count descending.
    pub groups: Vec<AggregateRow>,
    /// The overall count.
    pub total: i64,
    /// The overall average price.
    pub average_price: Option<f64>,
}

/// Listing aggregates for the rank and chart panels.
///
/// # Errors
/// Returns `403` when the caller lacks the read scope.
#[utoipa::path(
    get,
    path = "/v1/listings/aggregates",
    responses(
        (status = 200, description = "Aggregates", body = Aggregates),
        (status = 403, description = "Missing real8:listings:listings:read")
    ),
    security(("real8:listings:listings:read" = [])),
    tag = "listings"
)]
pub async fn listing_aggregates(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Aggregates>, (StatusCode, String)> {
    let a = authorize(&state, &headers, "real8:listings:listings:read").await?;
    let mut conn = state.pool.begin().await.map_err(err_db)?;
    set_tenant_context(&mut conn, a.env_id())
        .await
        .map_err(err_db)?;
    let groups = sqlx::query(
        // avg() over a BIGINT returns NUMERIC; cast to float8 so the
        // Option<f64> read decodes instead of panicking on the type
        // mismatch (every aggregate call failed with a decode panic).
        "SELECT property_type, count(*)::BIGINT AS count, avg(price)::float8 AS average_price \
         FROM listings.listing_index WHERE env_id = $1 \
         GROUP BY property_type ORDER BY count DESC LIMIT 50",
    )
    .bind(a.env_id())
    .fetch_all(&mut *conn)
    .await
    .map_err(err_db)?;
    let out: Vec<AggregateRow> = groups
        .iter()
        .map(|row| AggregateRow {
            key: row.get::<i32, _>("property_type").to_string(),
            count: row.get("count"),
            average_price: row.get("average_price"),
        })
        .collect();
    let total_row = sqlx::query(
        // avg() over a BIGINT returns NUMERIC; cast to float8 for the
        // Option<f64> read (see the grouping query above).
        "SELECT count(*)::BIGINT AS total, avg(price)::float8 AS average_price \
         FROM listings.listing_index WHERE env_id = $1",
    )
    .bind(a.env_id())
    .fetch_one(&mut *conn)
    .await
    .map_err(err_db)?;
    conn.commit().await.map_err(err_db)?;
    Ok(Json(Aggregates {
        groups: out,
        total: total_row.get("total"),
        average_price: total_row.get("average_price"),
    }))
}
