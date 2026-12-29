<!--
SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
SPDX-FileCopyrightText: Copyright Contributors to the Real8:Listings
SPDX-License-Identifier: Apache-2.0
-->

# Real8:Listings - Business Requirements & Functionality

> Audience: product owners and business analysts. See [architecture](README.md)
> and [detailed design](DESIGN.md).

## 1. Business Purpose

The normalized listing records. One record per board listing, keyed by board and index, with its address digest, transaction kind, status, price and living area; it publishes a change event so geo and valuation can react.

## 2. Business Scope (What the service Provides)

- A listing is keyed by board and index; a repeat updates the record and publishes a change event.
- The address digest is derived server-side from the address text, never supplied by a caller.
- The transaction must be `sale` or `lease`; the status one of the five lifecycle states.
- Every table carries forced row-level security on `env_id`.
- A structured query filter that cannot be compiled into bound parameters is a 400, never a silent full scan.
- An aggregate request with no matching rows returns an empty array, never a zero row.

## 3. Business Capabilities

| Capability | Business rule |
|---|---|
| A listing is keyed by board and index; a repeat updates the record and publishes a change event | A listing is keyed by board and index; a repeat updates the record and publishes a change event. |
| The address digest is derived server-side from the address text | The address digest is derived server-side from the address text, never supplied by a caller. |
| The transaction must be `sale` or `lease`; the status one of the five lifecycle states | The transaction must be `sale` or `lease`; the status one of the five lifecycle states. |
| Every table carries forced row-level security on `env_id` | Every table carries forced row-level security on `env_id`. |
| A filter the evaluator cannot compile is refused | A structured query filter that cannot be compiled into bound parameters is a 400, never a silent full scan. |
| No group yields no fabricated zero row | An aggregate request with no matching rows returns an empty array, never a zero row. |

## 4. Business Events (Outbound)

| Event | Fires when |
|---|---|
| `real8:listings:listing:changed` | A listing is created or changed |

## 5. Business Rules & Invariants

- A listing is keyed by board and index; a repeat updates the record and publishes a change event.
- The address digest is derived server-side from the address text, never supplied by a caller.
- The transaction must be `sale` or `lease`; the status one of the five lifecycle states.
- Every table carries forced row-level security on `env_id`.

## 6. Target-User Roles & Use Cases

| Role | Use case |
|---|---|
| Real estate agent | Reads and updates the records this service owns |
| Operator | Reviews the service's operator page in the console |
| Model operator | Loads the provisioned rows this service reads |

## 7. KPIs / Success Criteria

- A write commits in one transaction with its outbox and audit rows.
- A repeated request with the same key does not create a duplicate.
- Every operator page resolves and reads a served data endpoint.

## 8. Dependencies & Reliance on Other Services

| Dependency | Purpose |
|---|---|
| Sentin8:Auth | Token verification and workload identity |
| Shield | Authorization decisions |
| Sentin8:Bus | Domain events |
| Sentin8:Sys | Audit journal ingest |
| Sentin8:BFF | Ingress for the app and console |

## 9. Acceptance Criteria

- The unit tests pass.
- The router and the OpenAPI document stay in parity.
- Every registered SDUI page resolves and its data endpoint is served.

## 10. Open Business Questions

- See the group [BUSINESS.md](../BUSINESS.md) section 10.
