-- Curio v2 Initial Schema
CREATE EXTENSION IF NOT EXISTS pg_trgm;
CREATE EXTENSION IF NOT EXISTS pgcrypto;

-- Enums
CREATE TYPE license_type AS ENUM (
    'cc0',
    'public_domain',
    'cc_by',
    'cc_by_sa',
    'cc_by_nc',
    'restricted',
    'unknown'
);

CREATE TYPE media_kind AS ENUM ('iiif', 'direct_image', 'model_3d');
CREATE TYPE media_status AS ENUM ('pending', 'ready', 'broken');
CREATE TYPE ingestion_mode AS ENUM ('backfill', 'delta', 'reproject');
CREATE TYPE job_status AS ENUM ('queued', 'running', 'succeeded', 'failed', 'dead');

-- Sources
CREATE TABLE sources (
    id TEXT PRIMARY KEY,
    display_name TEXT NOT NULL,
    base_url TEXT NOT NULL,
    allowed_media_hosts TEXT[] NOT NULL,
    rate_limit_rps DOUBLE PRECISION NOT NULL DEFAULT 2.0,
    enabled BOOLEAN NOT NULL DEFAULT true,
    config JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Ingestion runs
CREATE TABLE ingestion_runs (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    source_id TEXT NOT NULL REFERENCES sources(id),
    mode ingestion_mode NOT NULL,
    status TEXT NOT NULL DEFAULT 'running',
    started_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    finished_at TIMESTAMPTZ,
    cursor_state JSONB,
    fetched_count BIGINT NOT NULL DEFAULT 0,
    inserted_count BIGINT NOT NULL DEFAULT 0,
    updated_count BIGINT NOT NULL DEFAULT 0,
    unchanged_count BIGINT NOT NULL DEFAULT 0,
    failed_count BIGINT NOT NULL DEFAULT 0,
    archived_count BIGINT NOT NULL DEFAULT 0,
    error_summary TEXT
);
CREATE INDEX idx_ingestion_runs_source_started ON ingestion_runs (source_id, started_at DESC);

-- Lossless landing layer
CREATE TABLE raw_objects (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    source_id TEXT NOT NULL REFERENCES sources(id),
    external_id TEXT NOT NULL,
    payload JSONB NOT NULL,
    payload_hash BYTEA NOT NULL,
    fetched_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_seen_run_id UUID REFERENCES ingestion_runs(id),
    UNIQUE (source_id, external_id)
);
CREATE INDEX idx_raw_objects_source_run ON raw_objects (source_id, last_seen_run_id);

-- Canonical application layer
CREATE TABLE objects (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    raw_object_id UUID NOT NULL UNIQUE REFERENCES raw_objects(id) ON DELETE CASCADE,
    source_id TEXT NOT NULL REFERENCES sources(id),
    external_id TEXT NOT NULL,
    source_url TEXT NOT NULL,
    title TEXT NOT NULL,
    object_type TEXT,
    display_date TEXT,
    year_start INT,
    year_end INT,
    summary TEXT,
    medium TEXT,
    dimensions_display TEXT,
    license license_type NOT NULL DEFAULT 'unknown',
    is_public_domain BOOLEAN NOT NULL DEFAULT false,
    has_primary_image BOOLEAN NOT NULL DEFAULT false,
    has_3d_model BOOLEAN NOT NULL DEFAULT false,
    quality_score SMALLINT NOT NULL DEFAULT 0,
    attributes JSONB NOT NULL DEFAULT '{}'::jsonb,
    is_archived BOOLEAN NOT NULL DEFAULT false,
    search_vector TSVECTOR,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (source_id, external_id)
);

CREATE INDEX idx_objects_search_vector ON objects USING GIN (search_vector);
CREATE INDEX idx_objects_title_trgm ON objects USING GIN (title gin_trgm_ops);
CREATE INDEX idx_objects_browse_default ON objects (is_archived, has_primary_image DESC, quality_score DESC, id);
CREATE INDEX idx_objects_filter_core ON objects (source_id, is_public_domain, year_start) WHERE NOT is_archived;
CREATE INDEX idx_objects_type ON objects (object_type) WHERE NOT is_archived;
CREATE INDEX idx_objects_has_3d ON objects (has_3d_model) WHERE has_3d_model AND NOT is_archived;

-- Normalized facet tables
CREATE TABLE object_makers (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    object_id UUID NOT NULL REFERENCES objects(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    sort_name TEXT,
    role TEXT NOT NULL DEFAULT 'unknown',
    qualifier TEXT,
    position SMALLINT NOT NULL DEFAULT 0
);
CREATE INDEX idx_object_makers_object ON object_makers (object_id);
CREATE INDEX idx_object_makers_name_trgm ON object_makers USING GIN (name gin_trgm_ops);

CREATE TABLE object_media (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    object_id UUID NOT NULL REFERENCES objects(id) ON DELETE CASCADE,
    kind media_kind NOT NULL,
    url TEXT NOT NULL,
    iiif_base_url TEXT,
    alt_text TEXT,
    width INT,
    height INT,
    license license_type NOT NULL DEFAULT 'unknown',
    is_primary BOOLEAN NOT NULL DEFAULT false,
    position SMALLINT NOT NULL DEFAULT 0,
    status media_status NOT NULL DEFAULT 'pending',
    checked_at TIMESTAMPTZ
);
CREATE INDEX idx_object_media_object ON object_media (object_id, position);
CREATE INDEX idx_object_media_primary ON object_media (object_id) WHERE is_primary;

CREATE TABLE object_tags (
    object_id UUID NOT NULL REFERENCES objects(id) ON DELETE CASCADE,
    tag TEXT NOT NULL,
    vocabulary TEXT NOT NULL DEFAULT 'local',
    PRIMARY KEY (object_id, tag, vocabulary)
);
CREATE INDEX idx_object_tags_tag ON object_tags (tag);

-- SKIP LOCKED job queue
CREATE TABLE ingestion_jobs (
    id BIGSERIAL PRIMARY KEY,
    job_type TEXT NOT NULL,
    source_id TEXT REFERENCES sources(id),
    payload JSONB NOT NULL DEFAULT '{}'::jsonb,
    status job_status NOT NULL DEFAULT 'queued',
    attempts SMALLINT NOT NULL DEFAULT 0,
    max_attempts SMALLINT NOT NULL DEFAULT 5,
    run_after TIMESTAMPTZ NOT NULL DEFAULT now(),
    locked_at TIMESTAMPTZ,
    locked_by TEXT,
    last_error TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_ingestion_jobs_poll ON ingestion_jobs (run_after, id) WHERE status = 'queued';
