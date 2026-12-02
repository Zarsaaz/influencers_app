-- C8 reports and admin (SPEC §3, §9): a guard against duplicate open reports and the
-- indexes the admin lists read.

-- One open report per (reporter, target, deal); a report without a deal counts as its
-- own key (`NULLS NOT DISTINCT`). Closed reports don't block a new one.
CREATE UNIQUE INDEX reports_one_open_key ON reports (reporter_id, target_user_id, deal_id)
    NULLS NOT DISTINCT
    WHERE status = 'open';

-- Report details: 10-2000 characters (the upper bound already exists).
ALTER TABLE reports
    ADD CONSTRAINT reports_details_min_length CHECK (char_length(details) >= 10);

-- `GET /admin/audit?action=`: an action or its prefix (`report` matches `report.create`).
CREATE INDEX audit_log_action_created_at_idx ON audit_log (action, created_at DESC);

-- `GET /admin/users`: newest first.
CREATE INDEX users_created_at_idx ON users (created_at DESC);

-- `GET /admin/orders`: newest first, optionally by status (`orders_status_idx` exists).
CREATE INDEX orders_created_at_idx ON orders (created_at DESC);
