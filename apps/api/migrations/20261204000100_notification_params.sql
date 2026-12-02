-- Notification params (C6): the values a notification's English `title`/`body` were
-- built from (deal title, other party, amount, date…), so the web app can render the
-- text in Roman Urdu. NULL for older rows (the web falls back to `title`/`body`).
ALTER TABLE notifications ADD COLUMN params jsonb;

ALTER TABLE notifications
    ADD CONSTRAINT notifications_params_object
    CHECK (params IS NULL OR jsonb_typeof(params) = 'object');
