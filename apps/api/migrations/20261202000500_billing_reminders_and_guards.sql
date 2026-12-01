-- C4 billing: pass-expiry reminders and database guards against double credits
-- (SPEC §6, §7, §10).

-- `pass_reminders` job: set when the "pass expiring" reminder went out. Extending the
-- pass clears it, so the new end date gets its own reminder.
ALTER TABLE passes ADD COLUMN reminded_at timestamptz;

CREATE INDEX passes_ends_at_unreminded_idx ON passes (ends_at) WHERE reminded_at IS NULL;

-- A purchase creates at most one pass (an extension updates the existing pass).
CREATE UNIQUE INDEX passes_order_id_key ON passes (order_id) WHERE order_id IS NOT NULL;

-- An order credits Sparks at most once per reason (`purchase` or `pass_grant`).
CREATE UNIQUE INDEX spark_ledger_order_credit_key
    ON spark_ledger (ref_id, reason)
    WHERE ref_type = 'order' AND reason IN ('purchase', 'pass_grant');

-- A paid order always records the provider transaction that paid it.
ALTER TABLE orders
    ADD CONSTRAINT orders_paid_has_provider_txn_id
    CHECK (status <> 'paid' OR provider_txn_id IS NOT NULL);
