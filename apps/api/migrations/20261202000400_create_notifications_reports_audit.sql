-- In-app notifications, user reports and the admin audit log (SPEC §3, §11).

-- Notifications ----------------------------------------------------------------

CREATE TABLE notifications (
    id         uuid        PRIMARY KEY,
    user_id    uuid        NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    -- e.g. `offer_received`, `deal_completed` (defined in code).
    kind       text        NOT NULL,
    title      text        NOT NULL,
    body       text        NOT NULL,
    -- Relative web app path, e.g. `/creator/deals/{id}`.
    link       text,
    read_at    timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),

    CONSTRAINT notifications_kind_format CHECK (kind ~ '^[a-z][a-z0-9_]{0,59}$'),
    CONSTRAINT notifications_title_length CHECK (char_length(title) BETWEEN 1 AND 200),
    CONSTRAINT notifications_body_length CHECK (char_length(body) <= 2000),
    CONSTRAINT notifications_link_length CHECK (char_length(link) <= 500)
);

CREATE INDEX notifications_user_id_read_at_idx ON notifications (user_id, read_at);
CREATE INDEX notifications_user_id_created_at_idx ON notifications (user_id, created_at DESC);

CREATE TRIGGER notifications_set_updated_at
    BEFORE UPDATE ON notifications
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- Reports ----------------------------------------------------------------------

CREATE TABLE reports (
    id              uuid        PRIMARY KEY,
    reporter_id     uuid        NOT NULL REFERENCES users (id),
    target_user_id  uuid        NOT NULL REFERENCES users (id),
    deal_id         uuid        REFERENCES deals (id),
    reason          text        NOT NULL,
    details         text        NOT NULL,
    status          text        NOT NULL DEFAULT 'open',
    resolution_note text,
    resolved_by     uuid        REFERENCES users (id),
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now(),

    CONSTRAINT reports_parties_differ CHECK (reporter_id <> target_user_id),
    CONSTRAINT reports_reason_check
        CHECK (reason IN ('fake_followers', 'non_payment', 'harassment', 'spam', 'other')),
    CONSTRAINT reports_details_length CHECK (char_length(details) <= 2000),
    CONSTRAINT reports_status_check CHECK (status IN ('open', 'resolved', 'dismissed')),
    CONSTRAINT reports_resolution_note_length CHECK (char_length(resolution_note) <= 2000),
    CONSTRAINT reports_closed_has_resolver CHECK (status = 'open' OR resolved_by IS NOT NULL)
);

CREATE INDEX reports_reporter_id_idx ON reports (reporter_id);
CREATE INDEX reports_target_user_id_idx ON reports (target_user_id);
CREATE INDEX reports_deal_id_idx ON reports (deal_id);
CREATE INDEX reports_resolved_by_idx ON reports (resolved_by);
CREATE INDEX reports_status_created_at_idx ON reports (status, created_at DESC);

CREATE TRIGGER reports_set_updated_at
    BEFORE UPDATE ON reports
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- Audit log --------------------------------------------------------------------

CREATE TABLE audit_log (
    id          uuid        PRIMARY KEY,
    -- NULL for actions without a signed-in actor (CLI, background jobs).
    actor_id    uuid        REFERENCES users (id),
    -- e.g. `user.suspend`, `admin.create`.
    action      text        NOT NULL,
    target_type text,
    target_id   uuid,
    meta        jsonb       NOT NULL DEFAULT '{}'::jsonb,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),

    CONSTRAINT audit_log_action_format CHECK (action ~ '^[a-z][a-z0-9_.]{0,79}$'),
    CONSTRAINT audit_log_target_pair CHECK ((target_type IS NULL) = (target_id IS NULL)),
    CONSTRAINT audit_log_meta_object CHECK (jsonb_typeof(meta) = 'object')
);

CREATE INDEX audit_log_actor_id_idx ON audit_log (actor_id, created_at DESC);
CREATE INDEX audit_log_target_idx ON audit_log (target_type, target_id);
CREATE INDEX audit_log_created_at_idx ON audit_log (created_at DESC);

CREATE TRIGGER audit_log_set_updated_at
    BEFORE UPDATE ON audit_log
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();
