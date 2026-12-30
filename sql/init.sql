-- SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
-- SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
-- SPDX-FileCopyrightText: Copyright Contributors to the Real8:Listings
-- SPDX-License-Identifier: Apache-2.0

-- Real8:Listings - schema `listings`: normalized listing records, agents,
-- offices and the listing-to-address link.

CREATE SCHEMA IF NOT EXISTS listings;

CREATE TABLE IF NOT EXISTS listings.listings (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    env_id          UUID NOT NULL,
    board_id        UUID NOT NULL,
    class_id        UUID NOT NULL,
    index           TEXT NOT NULL,
    transaction     TEXT NOT NULL CHECK (transaction IN ('sale','lease')),
    status          TEXT NOT NULL
                    CHECK (status IN ('active','closed','suspended','terminated','expired')),
    address         TEXT NOT NULL,
    address_digest  TEXT NOT NULL,
    price           BIGINT,
    bedrooms        INTEGER,
    bathrooms       DOUBLE PRECISION,
    living_area     INTEGER,
    tax             BIGINT,
    digest          TEXT NOT NULL,
    raw_object_key  TEXT,
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at      TIMESTAMPTZ,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (env_id, board_id, index)
);
CREATE INDEX IF NOT EXISTS idx_listings_digest
    ON listings.listings (env_id, address_digest);
CREATE INDEX IF NOT EXISTS idx_listings_board
    ON listings.listings (env_id, board_id, status);


-- Searchable listing index: the flattened fields the workspace filter
-- panel queries (the FSQuery field set). Kept beside the listing row so a
-- filter evaluates in SQL without walking the raw payload.
CREATE TABLE IF NOT EXISTS listings.listing_index (
    env_id          UUID NOT NULL,
    listing_id      UUID NOT NULL REFERENCES listings.listings (id) ON DELETE CASCADE,
    listing_index   TEXT NOT NULL,
    address         TEXT NOT NULL,
    address_digest  TEXT NOT NULL,
    board_id        UUID NOT NULL,
    status          TEXT NOT NULL,
    sale            BOOLEAN NOT NULL DEFAULT false,
    property_type   INTEGER NOT NULL DEFAULT 0,
    ownership       INTEGER NOT NULL DEFAULT 0,
    style           INTEGER NOT NULL DEFAULT 0,
    facing          INTEGER NOT NULL DEFAULT 0,
    basement        INTEGER NOT NULL DEFAULT 0,
    price           BIGINT,
    sold_price      BIGINT,
    list_price      BIGINT,
    maintenance     BIGINT,
    tax             BIGINT,
    bedrooms        INTEGER,
    bathrooms       DOUBLE PRECISION,
    dens            INTEGER,
    dom             INTEGER,
    cars            INTEGER,
    living_area     INTEGER,
    age             INTEGER,
    latitude        DOUBLE PRECISION,
    longitude       DOUBLE PRECISION,
    pool            BOOLEAN NOT NULL DEFAULT false,
    air_conditioning BOOLEAN NOT NULL DEFAULT false,
    fireplace       BOOLEAN NOT NULL DEFAULT false,
    garage          BOOLEAN NOT NULL DEFAULT false,
    waterfront      BOOLEAN NOT NULL DEFAULT false,
    balcony         BOOLEAN NOT NULL DEFAULT false,
    locker          BOOLEAN NOT NULL DEFAULT false,
    pet             BOOLEAN NOT NULL DEFAULT false,
    incl_water      BOOLEAN NOT NULL DEFAULT false,
    incl_heat       BOOLEAN NOT NULL DEFAULT false,
    incl_hydro      BOOLEAN NOT NULL DEFAULT false,
    incl_com_el     BOOLEAN NOT NULL DEFAULT false,
    incl_tax        BOOLEAN NOT NULL DEFAULT false,
    incl_parking    BOOLEAN NOT NULL DEFAULT false,
    incl_cac        BOOLEAN NOT NULL DEFAULT false,
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (env_id, listing_id)
);
CREATE INDEX IF NOT EXISTS idx_listing_index_board
    ON listings.listing_index (env_id, board_id, status);
CREATE INDEX IF NOT EXISTS idx_listing_index_price
    ON listings.listing_index (env_id, price);
CREATE INDEX IF NOT EXISTS idx_listing_index_geo
    ON listings.listing_index (env_id, latitude, longitude);
ALTER TABLE listings.listing_index ENABLE ROW LEVEL SECURITY;
ALTER TABLE listings.listing_index FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS listings_listing_index_tenant ON listings.listing_index;
CREATE POLICY listings_listing_index_tenant ON listings.listing_index
    USING (sentin8_context_initialized() AND env_id = sentin8_current_env_id())
    WITH CHECK (sentin8_context_initialized() AND env_id = sentin8_current_env_id());

CREATE TABLE IF NOT EXISTS listings.agents (
    env_id          UUID NOT NULL,
    agent_id        TEXT NOT NULL,
    name            TEXT NOT NULL,
    office_id       TEXT,
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (env_id, agent_id)
);

CREATE TABLE IF NOT EXISTS listings.offices (
    env_id          UUID NOT NULL,
    office_id       TEXT NOT NULL,
    name            TEXT NOT NULL,
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (env_id, office_id)
);

CREATE TABLE IF NOT EXISTS listings.listing_photos (
    env_id          UUID NOT NULL,
    listing_id      UUID NOT NULL REFERENCES listings.listings (id) ON DELETE CASCADE,
    sequence        INTEGER NOT NULL,
    object_key      TEXT NOT NULL,
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (env_id, listing_id, sequence)
);

ALTER TABLE listings.listings ENABLE ROW LEVEL SECURITY;
ALTER TABLE listings.listings FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS listings_listings_tenant ON listings.listings;
CREATE POLICY listings_listings_tenant ON listings.listings
    USING (sentin8_context_initialized() AND env_id = sentin8_current_env_id())
    WITH CHECK (sentin8_context_initialized() AND env_id = sentin8_current_env_id());
ALTER TABLE listings.agents ENABLE ROW LEVEL SECURITY;
ALTER TABLE listings.agents FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS listings_agents_tenant ON listings.agents;
CREATE POLICY listings_agents_tenant ON listings.agents
    USING (sentin8_context_initialized() AND env_id = sentin8_current_env_id())
    WITH CHECK (sentin8_context_initialized() AND env_id = sentin8_current_env_id());
ALTER TABLE listings.offices ENABLE ROW LEVEL SECURITY;
ALTER TABLE listings.offices FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS listings_offices_tenant ON listings.offices;
CREATE POLICY listings_offices_tenant ON listings.offices
    USING (sentin8_context_initialized() AND env_id = sentin8_current_env_id())
    WITH CHECK (sentin8_context_initialized() AND env_id = sentin8_current_env_id());
ALTER TABLE listings.listing_photos ENABLE ROW LEVEL SECURITY;
ALTER TABLE listings.listing_photos FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS listings_listing_photos_tenant ON listings.listing_photos;
CREATE POLICY listings_listing_photos_tenant ON listings.listing_photos
    USING (sentin8_context_initialized() AND env_id = sentin8_current_env_id())
    WITH CHECK (sentin8_context_initialized() AND env_id = sentin8_current_env_id());


-- Local outbox (DBX producer path: written in the same transaction as the
-- domain change; the shell's relay drains it to Sentin8:Bus).
CREATE TABLE IF NOT EXISTS listings.outbox (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    env_id              UUID NOT NULL,
    event_type          TEXT NOT NULL,
    stream_family       TEXT NOT NULL,
    payload             JSONB NOT NULL,
    publisher_id_token  TEXT,
    publisher_subject   TEXT,
    relayed             BOOLEAN NOT NULL DEFAULT false,
    relayed_at          TIMESTAMPTZ,
    relay_attempts      INTEGER NOT NULL DEFAULT 0,
    next_retry_at       TIMESTAMPTZ,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_listings_outbox_unrelayed
    ON listings.outbox (created_at) WHERE relayed = false;
ALTER TABLE listings.outbox ENABLE ROW LEVEL SECURITY;
ALTER TABLE listings.outbox FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS listings_outbox_select ON listings.outbox;
CREATE POLICY listings_outbox_select ON listings.outbox FOR SELECT
    USING (sentin8_context_initialized() AND env_id = sentin8_current_env_id());
DROP POLICY IF EXISTS listings_outbox_insert ON listings.outbox;
CREATE POLICY listings_outbox_insert ON listings.outbox FOR INSERT
    WITH CHECK (sentin8_context_initialized() AND env_id = sentin8_current_env_id());
DROP POLICY IF EXISTS listings_outbox_update ON listings.outbox;
CREATE POLICY listings_outbox_update ON listings.outbox FOR UPDATE
    USING (sentin8_context_initialized() AND env_id = sentin8_current_env_id());

CREATE OR REPLACE FUNCTION listings.listings_notify_outbox() RETURNS TRIGGER
LANGUAGE plpgsql AS $fn$
BEGIN
    PERFORM pg_notify('listings_outbox_changed', '');
    RETURN NEW;
END;
$fn$;
DROP TRIGGER IF EXISTS listings_outbox_notify ON listings.outbox;
CREATE TRIGGER listings_outbox_notify AFTER INSERT ON listings.outbox
    FOR EACH ROW EXECUTE FUNCTION listings.listings_notify_outbox();

-- Local audit spill journal (pushed to Sentin8:Sys by the shell).
CREATE TABLE IF NOT EXISTS listings.audit_journal (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    env_id          UUID NOT NULL,
    action          TEXT NOT NULL,
    target_resource_type TEXT,
    target_resource_id    TEXT,
    actor_user_id   TEXT,
    actor_subject_type TEXT,
    severity        TEXT NOT NULL DEFAULT 'info',
    correlation_id  TEXT,
    before_state    JSONB,
    after_state     JSONB,
    details         JSONB,
    pushed          BOOLEAN NOT NULL DEFAULT false,
    pushed_at       TIMESTAMPTZ,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_listings_audit_journal_unpushed
    ON listings.audit_journal (created_at) WHERE pushed = false;
ALTER TABLE listings.audit_journal ENABLE ROW LEVEL SECURITY;
ALTER TABLE listings.audit_journal FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS listings_audit_journal_dml ON listings.audit_journal;
CREATE POLICY listings_audit_journal_dml ON listings.audit_journal
    USING (sentin8_context_initialized() AND env_id = sentin8_current_env_id())
    WITH CHECK (sentin8_context_initialized() AND env_id = sentin8_current_env_id());

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'real8_listings_service') THEN
        ALTER ROLE real8_listings_service SET search_path = listings, public;
        GRANT USAGE ON SCHEMA listings TO real8_listings_service;
        GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA listings TO real8_listings_service;
        GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA listings TO real8_listings_service;
    END IF;
END $$;
