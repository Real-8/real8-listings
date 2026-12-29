<!--
SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
SPDX-FileCopyrightText: Copyright Contributors to the Real8:Listings
SPDX-License-Identifier: Apache-2.0
-->

# Real8:Listings - normalized listing records

[![License: Apache 2.0](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](LICENSE)

## 1. Summary

The normalized listing records. One record per board listing, keyed by board and index, with its address digest, transaction kind, status, price and living area; it publishes a change event so geo and valuation can react.

## 2. Motivation

Real estate data arrives from many boards in many shapes. The Listings service owns one piece of that data behind one schema and one PostgreSQL role, so a board is a registry row, a model is a provisioned row, and a place is a shared index rather than something every feature recomputes.

## 3. Architecture & High-Level Design

```mermaid
graph TD
    subgraph platform[\"Sentin8 platform\"]
        AUTH[\"Sentin8:Auth\"]
        SHIELD[\"Shield\"]
        BUS[\"Sentin8:Bus\"]
        SYS[\"Sentin8:Sys\"]
        BFF[\"Sentin8:BFF /proxy/real8-listings/*\"]
    end
    subgraph real8[\"real8 vertical\"]
        SVC[\"Real8:Listings\"]
        PEER[\"other real8 services\"]
    end
    PG[(real8 database, schema listings)]
    BFF -->|\"user token\"| SVC
    SVC <-->|\"FORCE RLS / listings schema\"| PG
    SVC -->|\"verify token\"| AUTH
    SVC -->|\"step-5 policy\"| SHIELD
    SVC -->|\"outbox relay / POST /v1/produce\"| BUS
    SVC -->|\"M2M / POST /v1/audit\"| SYS
    PEER -->|\"events\"| BUS
    BUS -->|\"events\"| PEER
```

The service runs as the `real8-listings` binary on the Sentin8 shell. It exposes its public routes and its SDUI operator surface over the `listings` schema. [DESIGN.md](DESIGN.md) documents the schema, the routes, the registration and the recovery behavior.

## 4. Key Traits and Data Structures

- `listings.listings` - keyed by `(env_id, board_id, index)`; One normalized listing per board index
- `listings.agents` - keyed by `(env_id, agent_id)`; Agent records
- `listings.offices` - keyed by `(env_id, office_id)`; Office records
- `listings.listing_photos` - keyed by `(env_id, listing_id, sequence)`; Listing photo object keys

## 5. Rationale, Trade-offs, and Alternatives

- **One schema and one role per service.** Cross-schema writes never happen; a change is a row plus its owner API or the Bus event.
- **Operator-provisioned rows over code constants.** A board, a regression prefix or a detector is a row an operator loads; a new one is data, not a release.
- **Outbox-first events.** The event row commits in the same transaction as the domain change; a Bus outage delays delivery but never loses it.
- **Rejected:** sharing one schema across services, geocoding or recomputing on the request path, storing credentials as values, and treating a missing row as a zero or default answer.

## 6. Internal Implementation & Invariants

- The query evaluator compiles a structured filter (field, operator, value, composite and/or) into bound parameters; a filter it cannot compile is a 400, never a silent full scan.
- The aggregate endpoint returns one row per grouping key; an empty group set is an empty list, never a zero row.
- `listings.listing_index` is the flat projection the query and aggregate routes read; the listing row is the source of truth.

- A listing is keyed by board and index; a repeat updates the record and publishes a change event.
- The address digest is derived server-side from the address text, never supplied by a caller.
- The transaction must be `sale` or `lease`; the status one of the five lifecycle states.
- Every table carries forced row-level security on `env_id`.

## 7. Unresolved Questions / Future Designs

- See the group [DESIGN.md](../DESIGN.md) section 10 and the vertical [BUSINESS.md](../BUSINESS.md) section 10.

## Full documentation

See [architecture](README.md), [detailed design](DESIGN.md), [business requirements](BUSINESS.md), [product](PRODUCT.md) and the [security model](SECURITY.md).
