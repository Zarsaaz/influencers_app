-- C9 security fixes (audit H2, M2, L5).

-- Session revocation that does not depend on Redis alone: the session extractor refuses
-- sessions created before this instant. Set whenever every session of the user is
-- revoked (password reset or change, suspension, `create-admin` reset).
ALTER TABLE users ADD COLUMN sessions_valid_after timestamptz;

-- Payment posts that fail signature verification keep metadata only: no payload, a
-- short reason. The `retention` job deletes them after 30 days.
ALTER TABLE payment_events ALTER COLUMN payload DROP NOT NULL;
ALTER TABLE payment_events ADD COLUMN reason text;
UPDATE payment_events SET payload = NULL, reason = 'invalid signature' WHERE NOT signature_ok;
ALTER TABLE payment_events
    ADD CONSTRAINT payment_events_reason_length CHECK (char_length(reason) <= 200),
    ADD CONSTRAINT payment_events_payload_only_when_signed
        CHECK (signature_ok = (payload IS NOT NULL));

CREATE INDEX payment_events_unsigned_received_at_idx
    ON payment_events (received_at) WHERE NOT signature_ok;

-- The `payment_reconcile` job scans pending orders by age.
CREATE INDEX orders_pending_created_at_idx ON orders (created_at) WHERE status = 'pending';
