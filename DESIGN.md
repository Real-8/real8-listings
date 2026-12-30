<!--
SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
SPDX-FileCopyrightText: Copyright Contributors to the Real8:Listings
SPDX-License-Identifier: Apache-2.0
-->

# Real8:Listings - Detailed Design Document

## 1. Scope & Context

The service owns the `listings` schema of the `real8` database and the `real8:listings` service identity. It owns no platform infrastructure and no other service's tables.

```mermaid
graph TD
    Caller -->|\"user token via BFF\"| Svc[Real8:Listings]
    Svc -->|\"FORCE RLS / listings schema\"| PG[(real8 database)]
    Svc -->|\"outbox / POST /v1/produce\"| Bus[Sentin8:Bus]
    Svc -->|\"POST /v1/audit\"| Sys[Sentin8:Sys]
    Svc -->|\"verify token\"| Auth[Sentin8:Auth]
    Svc -->|\"step-5 policy\"| Shield[Shield]
```

## 2. Runtime Architecture

```mermaid
graph TD
    subgraph Service
        Handle[HTTP handlers] --> State[AppState: config, pool, policy, workload map]
        Handle --> Store[(listings schema)]
        Store --> Outbox[outbox row]
        Store --> Audit[audit journal]
        Admin[SDUI admin surface] --> Store
    end
```

The service boots on `sentin8::shell` and loads the workload registry map for the certificate-fallback identity path. The shield policy engine is the one the shell booted; every handler verifies the identity then evaluates the action.

## 3. Data Model

- `listings.listings` - keyed by `(env_id, board_id, index)`; One normalized listing per board index
- `listings.agents` - keyed by `(env_id, agent_id)`; Agent records
- `listings.offices` - keyed by `(env_id, office_id)`; Office records
- `listings.listing_photos` - keyed by `(env_id, listing_id, sequence)`; Listing photo object keys

Every table enables and forces row-level security on `env_id`; the handler sets the tenant context on the connection before any statement. The `listings.outbox` and `listings.audit_journal` tables are created by the same `init.sql` and drained by the shell.

## 4. API Surface

| Route | Gate | Notes |
|---|---|---|
| `GET /v1/health` | none | Liveness |
| `GET /v1/listings` | `real8:listings:listings:read` | List listings |
| `GET /v1/listings/search` | `real8:listings:listings:read` | Search listings |
| `GET /v1/listings/{id}` | `real8:listings:listings:read` | Read one listing |
| `POST /v1/listings` | `real8:listings:listings:write` | Create or update a listing |
| `GET /v1/agents` | `real8:listings:agents:read` | List agents |
| `POST /v1/agents` | `real8:listings:agents:write` | Upsert an agent |
| `GET /v1/offices` | `real8:listings:agents:read` | List offices |
| `POST /v1/offices` | `real8:listings:agents:write` | Upsert an office |

The operator surface (`/v1/admin/ui/{*page}` and the admin data routes) reads the same schema; the page path is a wildcard so a two-segment page (`listings/new`) resolves. Emitted events:

| Event | When |
|---|---|
| `real8:listings:listing:changed` | A listing is created or changed |

### Query evaluator

`POST /v1/listings/query` accepts a structured body (`op`, `field`, `value`, optional composite `and`/`or` children) and compiles it in `src/query.rs` to a list of predicates plus bound values. The compiled predicate list is bound with `sqlx::QueryBuilder` for both the page query and its `COUNT`, so the placeholder numbering always matches the bound arguments. An unknown field or operator is a `400` with the field name; an empty body returns the unfiltered page. The listing index table (`listings.listing_index`) is the projection the evaluator scans; it is maintained from the listing write path.

### Aggregates

`GET /v1/listings/aggregates` groups the same index by a caller-named key and returns `count`, `sum` and `average` per group. No group yields an empty array. The route never returns a fabricated zero row. The average is cast to `float8` and the index projection aliases `listing_id AS id`, so the aggregate reads are a typed decode rather than a NUMERIC string and the workspace query scans the key the table actually has.

## 5. Cross-Cutting Concerns

### Authentication and authorization

Every handler verifies the bearer token (or the certificate workload identity) then evaluates the Shield action. The scope names are `real8:listings:*`.

### Tenant resolution and RLS

The handler resolves `env_id` from the verified identity, opens a transaction, and calls `sentin8_set_tenant_context` before any statement.

### Idempotency

A write is keyed by the entity's natural key; a repeated request with the same facts returns the existing row. The outbox writes in the same transaction.

### Audit journaling

A mutation writes an audit event in the same transaction. The shell pushes pending journal rows to `Sentin8:Sys` and retries on failure.

### Health and readiness

`/v1/health` returns status, service name, version and build hash.

## 6. Failure Modes & Recovery

| Situation | Behavior |
|---|---|
| Bus outage | The outbox row persists and the relay retries |
| Sys audit outage | Journal rows persist and the push loop retries |
| Database outage | The transaction rolls back; the handler returns 500 |
| Missing registry row | The handler refuses or reports the absence, never a fabricated value |

## 7. Concurrency & Performance Model

Reads are bounded by a limit on the list routes; writes are single-transaction. No handler calls another service on the request path.

## 8. Invariants, Insecure-Defaults Rejected, Unsafe Rationale

- A listing is keyed by board and index; a repeat updates the record and publishes a change event.
- The address digest is derived server-side from the address text, never supplied by a caller.
- The transaction must be `sale` or `lease`; the status one of the five lifecycle states.
- Every table carries forced row-level security on `env_id`.

No `unsafe` code exists; the build forbids it.

## 9. Testing Strategy

- Unit tests pin the pure validation rules.
- Contract tests pin the SDUI surface and router-spec parity.
- The end-to-end suite drives the BFF proxy only.

## 10. Open Questions

- The index projection is refreshed on write. A board feed with a high write rate may need a queued rebuild; the query contract stays the same.

- See the group [DESIGN.md](../DESIGN.md) section 10.
