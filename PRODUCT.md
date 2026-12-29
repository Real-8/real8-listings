<!--
SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
SPDX-FileCopyrightText: Copyright Contributors to the Real8:Listings
SPDX-License-Identifier: Apache-2.0
-->

# Real8:Listings - normalized listing records

The normalized listing records. One record per board listing, keyed by board and index, with its address digest, transaction kind, status, price and living area; it publishes a change event so geo and valuation can react.

## Use cases

- A listing is keyed by board and index; a repeat updates the record and publishes a change event.
- The address digest is derived server-side from the address text, never supplied by a caller.
- The transaction must be `sale` or `lease`; the status one of the five lifecycle states.
- Every table carries forced row-level security on `env_id`.

## Full documentation

See [architecture](README.md), [detailed design](DESIGN.md), [business
requirements](BUSINESS.md) and the [security model](SECURITY.md).
