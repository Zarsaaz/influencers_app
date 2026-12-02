-- C10 platform owner console (SPEC §17): traffic rollups, captured WARN/ERROR logs and
-- background job runs. Like every table, each has `created_at` / `updated_at` maintained
-- by `set_updated_at()` (the trigger only fires on UPDATE, so inserts stay cheap).

-- Traffic per hour -------------------------------------------------------------

-- `api`: one row per (hour, route template, status class) with request count, latency
-- sum and latency histogram (buckets <=50, <=100, <=250, <=500, <=1000, <=2500, >2500 ms).
-- `page`: one row per (hour, page path) with page views (status_class NULL).
-- `visitors`: one row per hour (key '') with the hour's unique visitors (status_class
-- NULL).
CREATE TABLE traffic_hourly (
    hour            timestamptz NOT NULL,
    kind            text        NOT NULL,
    key             text        NOT NULL,
    status_class    smallint,
    count           bigint      NOT NULL DEFAULT 0,
    latency_ms_sum  bigint      NOT NULL DEFAULT 0,
    latency_buckets bigint[]    NOT NULL DEFAULT '{}',
    rate_limited    bigint      NOT NULL DEFAULT 0,
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now(),

    CONSTRAINT traffic_hourly_kind_check CHECK (kind IN ('api', 'page', 'visitors')),
    CONSTRAINT traffic_hourly_hour_aligned
        CHECK (date_trunc('hour', hour AT TIME ZONE 'UTC') = hour AT TIME ZONE 'UTC'),
    CONSTRAINT traffic_hourly_status_class_check
        CHECK (status_class IS NULL OR status_class BETWEEN 2 AND 5),
    CONSTRAINT traffic_hourly_status_class_for_api
        CHECK ((kind = 'api') = (status_class IS NOT NULL)),
    CONSTRAINT traffic_hourly_key_length CHECK (char_length(key) <= 200),
    CONSTRAINT traffic_hourly_counts_positive
        CHECK (count >= 0 AND latency_ms_sum >= 0 AND rate_limited >= 0)
);

-- The upsert target: NULL status classes (pages, visitors) count as one key.
CREATE UNIQUE INDEX traffic_hourly_key_idx
    ON traffic_hourly (hour, kind, key, (COALESCE(status_class, 0)));
-- Range reads per kind, and the retention delete.
CREATE INDEX traffic_hourly_kind_hour_idx ON traffic_hourly (kind, hour DESC);

CREATE TRIGGER traffic_hourly_set_updated_at
    BEFORE UPDATE ON traffic_hourly
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- Traffic per day (Asia/Karachi dates) ------------------------------------------

CREATE TABLE traffic_daily (
    day        date        NOT NULL,
    kind       text        NOT NULL,
    count      bigint      NOT NULL DEFAULT 0,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),

    PRIMARY KEY (day, kind),
    CONSTRAINT traffic_daily_kind_check CHECK (kind IN ('visitors', 'dau', 'page_views')),
    CONSTRAINT traffic_daily_count_positive CHECK (count >= 0)
);

CREATE TRIGGER traffic_daily_set_updated_at
    BEFORE UPDATE ON traffic_daily
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- Application logs (WARN and ERROR events) --------------------------------------

CREATE TABLE app_logs (
    -- UUIDv7 made when the event was captured, so it sorts like `at`.
    id         uuid        PRIMARY KEY,
    at         timestamptz NOT NULL,
    level      text        NOT NULL,
    target     text        NOT NULL,
    message    text        NOT NULL,
    request_id text,
    -- Event fields, with secret-looking ones redacted before they are stored.
    fields     jsonb       NOT NULL DEFAULT '{}'::jsonb,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),

    CONSTRAINT app_logs_level_check CHECK (level IN ('warn', 'error')),
    CONSTRAINT app_logs_target_length CHECK (char_length(target) <= 200),
    CONSTRAINT app_logs_message_length CHECK (char_length(message) <= 4000),
    CONSTRAINT app_logs_request_id_length CHECK (char_length(request_id) <= 128),
    CONSTRAINT app_logs_fields_object CHECK (jsonb_typeof(fields) = 'object')
);

CREATE INDEX app_logs_at_idx ON app_logs (at DESC);
CREATE INDEX app_logs_level_idx ON app_logs (level, id DESC);

CREATE TRIGGER app_logs_set_updated_at
    BEFORE UPDATE ON app_logs
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- Background job runs -----------------------------------------------------------

CREATE TABLE job_runs (
    id          uuid        PRIMARY KEY,
    job         text        NOT NULL,
    started_at  timestamptz NOT NULL,
    -- NULL while running (or when the process died mid-run).
    finished_at timestamptz,
    ok          boolean,
    -- The job's report, or `{"error": …}` when it failed.
    report      jsonb,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),

    CONSTRAINT job_runs_job_format CHECK (job ~ '^[a-z][a-z0-9_]{0,59}$'),
    CONSTRAINT job_runs_finished_after_start
        CHECK (finished_at IS NULL OR finished_at >= started_at)
);

CREATE INDEX job_runs_job_started_at_idx ON job_runs (job, started_at DESC);
CREATE INDEX job_runs_started_at_idx ON job_runs (started_at);

CREATE TRIGGER job_runs_set_updated_at
    BEFORE UPDATE ON job_runs
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();
