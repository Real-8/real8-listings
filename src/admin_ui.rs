// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Real8:Listings
// SPDX-License-Identifier: Apache-2.0

//! Real8:Listings operator surface - SDUI page and data definitions
//! (`DESIGN.md` §4).

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use sentin8::sdui::page::{AdminPage, AdminUiPage};
use sentin8::sdui::response::AdminUiResponse;
use sentin8::sdui::widget::{
    FormFieldOption, FormFieldType, FormMethod, SduiWidget, TextAlign, WidgetCard,
    WidgetDataTable, WidgetDataTableColumn, WidgetForm, WidgetFormField, WidgetText,
    WidgetTextType,
};
use sqlx::Row;
use uuid::Uuid;

use crate::handlers::AppState;

/// Scopes that may open the listings operator surface.
const READ_SCOPES: &[&str] = &["real8:listings:listings:read", "real8:listings:agents:read"];

/// Authorize any one of the given Shield actions after identity verification.
async fn authorize_any(
    state: &AppState,
    headers: &HeaderMap,
    actions: &[&str],
) -> Result<crate::auth::AuthContext, (StatusCode, String)> {
    let a = crate::auth::verify(&state.workload_registry, &state.config, headers).await?;
    let mut last = None;
    for action in actions {
        match crate::policy::require(
            &state.policy,
            &a,
            headers,
            sentin8::shield::EvalTarget::new(*action),
        )
        .await
        {
            Ok(_) => return Ok(a),
            Err(error) => last = Some(error),
        }
    }
    Err(last.unwrap_or((
        StatusCode::FORBIDDEN,
        "missing a real8:listings read scope".into(),
    )))
}

fn db_err() -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, "database error".into())
}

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

fn int_value(value: &serde_json::Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
}

fn text_value(value: &serde_json::Value) -> Option<String> {
    value
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn uuid_value(value: &serde_json::Value) -> Option<Uuid> {
    value.as_str().and_then(|s| Uuid::parse_str(s.trim()).ok())
}

fn col(key: &str, label: &str, sortable: bool) -> WidgetDataTableColumn {
    WidgetDataTableColumn {
        key: key.into(),
        label: label.into(),
        sortable,
        width: None,
        format: None,
    }
}

fn table(columns: Vec<WidgetDataTableColumn>, endpoint: &str, empty: &str) -> SduiWidget {
    SduiWidget::DataTable(WidgetDataTable {
        columns,
        data_endpoint: endpoint.into(),
        sortable: true,
        filterable: true,
        page_size: 50,
        empty_message: Some(empty.into()),
        row_link: None,
        row_actions: vec![],
    })
}

fn card(title: &str, body: &str) -> SduiWidget {
    SduiWidget::Card(WidgetCard {
        title: Some(title.into()),
        subtitle: None,
        children: vec![SduiWidget::Text(WidgetText {
            text: body.into(),
            text_type: WidgetTextType::Body,
            align: TextAlign::Left,
            max_lines: None,
        })],
        actions: vec![],
    })
}

fn form_field(
    key: &str,
    label: &str,
    field_type: FormFieldType,
    required: bool,
    placeholder: Option<&str>,
    help_text: Option<&str>,
) -> WidgetFormField {
    WidgetFormField {
        key: key.into(),
        label: label.into(),
        field_type,
        required,
        placeholder: placeholder.map(Into::into),
        default_value: None,
        options: None,
        validation: None,
        width: None,
        help_text: help_text.map(Into::into),
        visible_if: None,
    }
}

/// A form field carrying select options.
fn form_field_with_options(
    key: &str,
    label: &str,
    field_type: FormFieldType,
    required: bool,
    placeholder: Option<&str>,
    help_text: Option<&str>,
    options: Vec<FormFieldOption>,
) -> WidgetFormField {
    WidgetFormField {
        options: Some(options),
        ..form_field(key, label, field_type, required, placeholder, help_text)
    }
}

/// The transaction kinds a listing may declare (`DESIGN.md` §3).
fn transaction_options() -> Vec<FormFieldOption> {
    vec![
        FormFieldOption {
            value: "sale".into(),
            label: "Sale".into(),
        },
        FormFieldOption {
            value: "lease".into(),
            label: "Lease".into(),
        },
    ]
}

/// The lifecycle statuses a listing may carry (`DESIGN.md` §3).
fn status_options() -> Vec<FormFieldOption> {
    vec![
        FormFieldOption {
            value: "active".into(),
            label: "Active".into(),
        },
        FormFieldOption {
            value: "closed".into(),
            label: "Closed".into(),
        },
        FormFieldOption {
            value: "suspended".into(),
            label: "Suspended".into(),
        },
        FormFieldOption {
            value: "terminated".into(),
            label: "Terminated".into(),
        },
        FormFieldOption {
            value: "expired".into(),
            label: "Expired".into(),
        },
    ]
}

/// Resolve one admin page definition, or `None` for an unknown route.
///
/// Pure: no state, no authentication. The handler authorizes and then calls
/// this; the contract test asserts every registered page resolves.
pub fn page_definition(page: &str) -> Option<AdminUiPage> {
    match page {
        "overview" => Some(
            AdminPage::new("Listings Overview")
                .widget(card(
                    "Normalized listings",
                    "Real8:Listings stores one normalized record per board listing. \
                 A listing references its board and class and carries a normalized \
                 address digest, so the geo index and the board metadata agree on the \
                 same property.",
                ))
                .widget(table(
                    vec![col("metric", "Metric", true), col("value", "Value", true)],
                    "/overview",
                    "No listing activity yet.",
                ))
                .build(),
        ),
        "listings" => Some(
            AdminPage::new("Listings")
                .widget(card(
                    "Recorded listings",
                    "Each listing is keyed by board and index. A repeat with the same key \
                 updates the record and publishes a change event so geo resolves the \
                 address and valuation refreshes its comparables.",
                ))
                .widget(table(
                    vec![
                        col("index", "Index", true),
                        col("address", "Address", true),
                        col("transaction", "Transaction", true),
                        col("status", "Status", true),
                        col("price", "Price", true),
                        col("living_area", "Area", true),
                    ],
                    "/listings",
                    "No listings recorded yet.",
                ))
                .build(),
        ),
        "listings/new" => Some(
            AdminPage::new("New Listing")
                .widget(card(
                    "Listing entry",
                    "Store one normalized listing. The board and class identifiers come \
                 from the MLS registry; the address digest is computed server-side from \
                 the address text.",
                ))
                .widget(SduiWidget::Form(WidgetForm {
                    fields: vec![
                        form_field(
                            "board_id",
                            "Board id",
                            FormFieldType::Text,
                            true,
                            Some("board uuid"),
                            None,
                        ),
                        form_field(
                            "class_id",
                            "Class id",
                            FormFieldType::Text,
                            true,
                            Some("class uuid"),
                            None,
                        ),
                        form_field(
                            "index",
                            "Listing index",
                            FormFieldType::Text,
                            true,
                            Some("T1001"),
                            None,
                        ),
                        form_field_with_options(
                            "transaction",
                            "Transaction",
                            FormFieldType::Select,
                            true,
                            Some("sale"),
                            Some("sale or lease"),
                            transaction_options(),
                        ),
                        form_field_with_options(
                            "status",
                            "Status",
                            FormFieldType::Select,
                            true,
                            Some("active"),
                            Some("active, closed, suspended, terminated or expired"),
                            status_options(),
                        ),
                        form_field(
                            "address",
                            "Address",
                            FormFieldType::Text,
                            true,
                            Some("12 King Street, Toronto, ON"),
                            None,
                        ),
                        form_field("price", "Price", FormFieldType::Number, false, None, None),
                        form_field("tax", "Tax", FormFieldType::Number, false, None, None),
                        form_field(
                            "living_area",
                            "Living area (sq ft)",
                            FormFieldType::Number,
                            false,
                            None,
                            None,
                        ),
                    ],
                    submit_endpoint: "/v1/admin/listings".into(),
                    submit_label: "Store listing".into(),
                    cancel_label: "Cancel".into(),
                    method: FormMethod::Post,
                }))
                .build(),
        ),
        "agents" => Some(
            AdminPage::new("Agents")
                .widget(card(
                    "Agent records",
                    "An agent record carries the board's agent identifier, the name and \
                 the office the agent belongs to.",
                ))
                .widget(table(
                    vec![
                        col("agent_id", "Agent", true),
                        col("name", "Name", true),
                        col("office_id", "Office", true),
                    ],
                    "/agents",
                    "No agent records yet.",
                ))
                .build(),
        ),
        "offices" => Some(
            AdminPage::new("Offices")
                .widget(card(
                    "Office records",
                    "An office record carries the board's office identifier and the name.",
                ))
                .widget(table(
                    vec![col("office_id", "Office", true), col("name", "Name", true)],
                    "/offices",
                    "No office records yet.",
                ))
                .build(),
        ),
        "settings" => Some(
            AdminPage::new("Listings Settings")
                .widget(card(
                    "Listing posture",
                    "The listing index is keyed by board and index; the address digest is \
                 derived server-side and never supplied by the caller.",
                ))
                .widget(table(
                    vec![col("key", "Setting", true), col("value", "Value", false)],
                    "/settings",
                    "No settings.",
                ))
                .build(),
        ),
        _ => None,
    }
}

/// `GET /v1/admin/ui/{page}` - SDUI page definitions for the listings surface.
///
/// # Errors
/// Returns `403` when the caller holds no listings read scope and `404` for an
/// unknown page route.
#[utoipa::path(
    get,
    path = "/v1/admin/ui/{page}",
    params(("page" = String, Path, description = "Admin UI page route")),
    responses(
        (status = 200, description = "SDUI page definition", body = sentin8::sdui::AdminUiResponse),
        (status = 403, description = "Caller lacks a real8:listings read scope"),
        (status = 404, description = "Unknown page")
    ),
    security(("real8:listings:listings:read" = [])),
    tag = "admin-ui"
)]
pub async fn get_admin_ui(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(page): Path<String>,
) -> Result<Json<AdminUiResponse>, (StatusCode, String)> {
    let _ = authorize_any(&state, &headers, READ_SCOPES).await?;
    let Some(def) = page_definition(&page) else {
        return Err((
            StatusCode::NOT_FOUND,
            format!("Unknown admin UI page: {page}"),
        ));
    };
    Ok(Json(AdminUiResponse::page(def)))
}

/// `GET /v1/admin/overview` - the listing counters.
#[utoipa::path(
    get,
    path = "/v1/admin/overview",
    responses(
        (status = 200, description = "Overview metrics"),
        (status = 403, description = "Caller lacks a real8:listings read scope")
    ),
    security(("real8:listings:listings:read" = [])),
    tag = "admin-ui"
)]
pub async fn admin_overview(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let a = authorize_any(&state, &headers, READ_SCOPES).await?;
    let env_id = a.env_id();
    let mut conn = state.pool.begin().await.map_err(|_| db_err())?;
    set_tenant_context(&mut conn, env_id)
        .await
        .map_err(|_| db_err())?;
    let metrics: Vec<(&str, &str)> = vec![
        (
            "Listings",
            "SELECT count(*)::BIGINT FROM listings.listings WHERE env_id = $1",
        ),
        (
            "Active listings",
            "SELECT count(*)::BIGINT FROM listings.listings WHERE env_id = $1 AND status = 'active'",
        ),
        (
            "Agents",
            "SELECT count(*)::BIGINT FROM listings.agents WHERE env_id = $1",
        ),
        (
            "Offices",
            "SELECT count(*)::BIGINT FROM listings.offices WHERE env_id = $1",
        ),
    ];
    let mut rows = Vec::with_capacity(metrics.len());
    for (metric, sql) in metrics {
        let value: i64 = sqlx::query_scalar(sql)
            .bind(env_id)
            .fetch_one(&mut *conn)
            .await
            .map_err(|_| db_err())?;
        rows.push(serde_json::json!({ "id": metric, "metric": metric, "value": value }));
    }
    conn.commit().await.map_err(|_| db_err())?;
    Ok(Json(serde_json::Value::Array(rows)))
}

/// `GET /v1/admin/listings` - the listing rows.
#[utoipa::path(
    get,
    path = "/v1/admin/listings",
    responses(
        (status = 200, description = "Listings"),
        (status = 403, description = "Caller lacks a real8:listings read scope")
    ),
    security(("real8:listings:listings:read" = [])),
    tag = "admin-ui"
)]
pub async fn admin_listings(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let a = authorize_any(&state, &headers, READ_SCOPES).await?;
    let env_id = a.env_id();
    let mut conn = state.pool.begin().await.map_err(|_| db_err())?;
    set_tenant_context(&mut conn, env_id)
        .await
        .map_err(|_| db_err())?;
    let rows = sqlx::query(
        "SELECT id, board_id, class_id, index, transaction, status, address, price, living_area \
         FROM listings.listings WHERE env_id = $1 ORDER BY updated_at DESC LIMIT 200",
    )
    .bind(env_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(|_| db_err())?;
    conn.commit().await.map_err(|_| db_err())?;
    let out: Vec<serde_json::Value> = rows
        .iter()
        .map(|row| {
            let id: Uuid = row.get("id");
            serde_json::json!({
                "id": id.to_string(),
                "board_id": row.get::<Uuid, _>("board_id").to_string(),
                "class_id": row.get::<Uuid, _>("class_id").to_string(),
                "index": row.get::<String, _>("index"),
                "transaction": row.get::<String, _>("transaction"),
                "status": row.get::<String, _>("status"),
                "address": row.get::<String, _>("address"),
                "price": row.get::<Option<i64>, _>("price"),
                "living_area": row.get::<Option<i32>, _>("living_area"),
            })
        })
        .collect();
    Ok(Json(serde_json::Value::Array(out)))
}

/// `POST /v1/admin/listings` - store one listing from the SDUI form.
#[utoipa::path(
    post,
    path = "/v1/admin/listings",
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "Redirect to listings"),
        (status = 400, description = "Invalid form input"),
        (status = 403, description = "Caller lacks real8:listings:listings:write")
    ),
    security(("real8:listings:listings:write" = [])),
    tag = "admin-ui"
)]
pub async fn admin_upsert_listing(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Result<Json<AdminUiResponse>, (StatusCode, String)> {
    let _ = authorize_any(&state, &headers, &["real8:listings:listings:write"]).await?;
    let request = crate::handlers::ListingBody {
        board_id: uuid_value(&body["board_id"]).ok_or_else(|| {
            (
                StatusCode::BAD_REQUEST,
                "board_id must be a uuid".to_string(),
            )
        })?,
        class_id: uuid_value(&body["class_id"]).ok_or_else(|| {
            (
                StatusCode::BAD_REQUEST,
                "class_id must be a uuid".to_string(),
            )
        })?,
        index: text_value(&body["index"])
            .ok_or_else(|| (StatusCode::BAD_REQUEST, "index is required".to_string()))?,
        transaction: text_value(&body["transaction"]).ok_or_else(|| {
            (
                StatusCode::BAD_REQUEST,
                "transaction is required".to_string(),
            )
        })?,
        status: text_value(&body["status"])
            .ok_or_else(|| (StatusCode::BAD_REQUEST, "status is required".to_string()))?,
        address: text_value(&body["address"])
            .ok_or_else(|| (StatusCode::BAD_REQUEST, "address is required".to_string()))?,
        price: int_value(&body["price"]),
        tax: int_value(&body["tax"]),
        living_area: int_value(&body["living_area"]).map(|v| v as i32),
        raw: None,
    };
    let _ = crate::handlers::upsert_listing(State(state), headers, Json(request)).await?;
    Ok(Json(AdminUiResponse::redirect("listings")))
}

/// `GET /v1/admin/agents` - the agent records.
#[utoipa::path(
    get,
    path = "/v1/admin/agents",
    responses(
        (status = 200, description = "Agents"),
        (status = 403, description = "Caller lacks a real8:listings read scope")
    ),
    security(("real8:listings:agents:read" = [])),
    tag = "admin-ui"
)]
pub async fn admin_agents(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let a = authorize_any(&state, &headers, READ_SCOPES).await?;
    let env_id = a.env_id();
    let mut conn = state.pool.begin().await.map_err(|_| db_err())?;
    set_tenant_context(&mut conn, env_id)
        .await
        .map_err(|_| db_err())?;
    let rows = sqlx::query(
        "SELECT agent_id, name, office_id FROM listings.agents \
         WHERE env_id = $1 ORDER BY name LIMIT 200",
    )
    .bind(env_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(|_| db_err())?;
    conn.commit().await.map_err(|_| db_err())?;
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

/// `GET /v1/admin/offices` - the office records.
#[utoipa::path(
    get,
    path = "/v1/admin/offices",
    responses(
        (status = 200, description = "Offices"),
        (status = 403, description = "Caller lacks a real8:listings read scope")
    ),
    security(("real8:listings:agents:read" = [])),
    tag = "admin-ui"
)]
pub async fn admin_offices(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let a = authorize_any(&state, &headers, READ_SCOPES).await?;
    let env_id = a.env_id();
    let mut conn = state.pool.begin().await.map_err(|_| db_err())?;
    set_tenant_context(&mut conn, env_id)
        .await
        .map_err(|_| db_err())?;
    let rows = sqlx::query(
        "SELECT office_id, name FROM listings.offices WHERE env_id = $1 ORDER BY name LIMIT 200",
    )
    .bind(env_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(|_| db_err())?;
    conn.commit().await.map_err(|_| db_err())?;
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

/// `GET /v1/admin/settings` - the listings posture rows.
#[utoipa::path(
    get,
    path = "/v1/admin/settings",
    responses(
        (status = 200, description = "Settings"),
        (status = 403, description = "Caller lacks a real8:listings read scope")
    ),
    security(("real8:listings:listings:read" = [])),
    tag = "admin-ui"
)]
pub async fn admin_settings(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let a = authorize_any(&state, &headers, READ_SCOPES).await?;
    let rows = vec![
        serde_json::json!({
            "id": "environment",
            "key": "Environment",
            "value": a.env_id().to_string(),
        }),
        serde_json::json!({
            "id": "key",
            "key": "Listing key",
            "value": "board and index - a repeat updates the record",
        }),
        serde_json::json!({
            "id": "digest",
            "key": "Address digest",
            "value": "derived server-side; the caller never supplies it",
        }),
    ];
    Ok(Json(serde_json::Value::Array(rows)))
}
