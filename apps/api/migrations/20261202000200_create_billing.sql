-- Billing: Sparks wallet + ledger, passes, orders and raw payment events (SPEC §3, §6, §7).
-- Money is always integer paisa (`bigint`).

-- Orders -----------------------------------------------------------------------

CREATE TABLE orders (
    id              uuid        PRIMARY KEY,
    user_id         uuid        NOT NULL REFERENCES users (id),
    product         text        NOT NULL,
    amount_paisa    bigint      NOT NULL,
    method          text        NOT NULL,
    provider        text        NOT NULL,
    status          text        NOT NULL DEFAULT 'pending',
    provider_txn_id text,
    paid_at         timestamptz,
    failure_reason  text,
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now(),

    -- Idempotency: a provider transaction can mark at most one order paid.
    CONSTRAINT orders_provider_txn_id_key UNIQUE (provider_txn_id),
    CONSTRAINT orders_product_check
        CHECK (product IN ('spark_5', 'spark_15', 'brand_pass', 'creator_pass')),
    CONSTRAINT orders_amount_positive CHECK (amount_paisa > 0),
    CONSTRAINT orders_method_check CHECK (method IN ('jazzcash', 'easypaisa', 'card')),
    CONSTRAINT orders_provider_check
        CHECK (provider IN ('mock', 'jazzcash', 'easypaisa', 'card')),
    CONSTRAINT orders_status_check
        CHECK (status IN ('pending', 'paid', 'failed', 'cancelled')),
    CONSTRAINT orders_paid_has_paid_at CHECK (status <> 'paid' OR paid_at IS NOT NULL),
    CONSTRAINT orders_failure_reason_length CHECK (char_length(failure_reason) <= 500)
);

CREATE INDEX orders_user_id_created_at_idx ON orders (user_id, created_at DESC);
CREATE INDEX orders_status_idx ON orders (status);

CREATE TRIGGER orders_set_updated_at
    BEFORE UPDATE ON orders
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- Raw payment provider payloads (audit) ----------------------------------------

CREATE TABLE payment_events (
    id           uuid        PRIMARY KEY,
    provider     text        NOT NULL,
    order_id     uuid        REFERENCES orders (id),
    payload      jsonb       NOT NULL,
    signature_ok boolean     NOT NULL,
    received_at  timestamptz NOT NULL DEFAULT now(),
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),

    CONSTRAINT payment_events_provider_check
        CHECK (provider IN ('mock', 'jazzcash', 'easypaisa', 'card'))
);

CREATE INDEX payment_events_order_id_idx ON payment_events (order_id);

CREATE TRIGGER payment_events_set_updated_at
    BEFORE UPDATE ON payment_events
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- Wallets (cached Sparks balance) ----------------------------------------------

-- Invariant: `sparks = SUM(spark_ledger.delta)` for the user. Every change writes the
-- ledger row and updates the wallet in the same transaction.
CREATE TABLE wallets (
    user_id    uuid        PRIMARY KEY REFERENCES users (id),
    sparks     integer     NOT NULL DEFAULT 0,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),

    CONSTRAINT wallets_sparks_not_negative CHECK (sparks >= 0)
);

CREATE TRIGGER wallets_set_updated_at
    BEFORE UPDATE ON wallets
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- Sparks ledger ----------------------------------------------------------------

CREATE TABLE spark_ledger (
    id         uuid        PRIMARY KEY,
    user_id    uuid        NOT NULL REFERENCES users (id),
    delta      integer     NOT NULL,
    reason     text        NOT NULL,
    -- What caused the change (an order, a deal offer, a pass).
    ref_type   text,
    ref_id     uuid,
    note       text,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),

    CONSTRAINT spark_ledger_delta_not_zero CHECK (delta <> 0),
    CONSTRAINT spark_ledger_reason_check
        CHECK (reason IN ('purchase', 'pass_grant', 'offer_hold', 'offer_refund', 'admin_adjust')),
    -- Credits are positive, the offer hold is a debit; admins can go either way.
    CONSTRAINT spark_ledger_delta_sign CHECK (
        CASE reason
            WHEN 'offer_hold' THEN delta < 0
            WHEN 'admin_adjust' THEN true
            ELSE delta > 0
        END
    ),
    CONSTRAINT spark_ledger_ref_type_check CHECK (ref_type IN ('order', 'deal', 'pass')),
    CONSTRAINT spark_ledger_ref_pair CHECK ((ref_type IS NULL) = (ref_id IS NULL)),
    CONSTRAINT spark_ledger_note_length CHECK (char_length(note) <= 500)
);

CREATE INDEX spark_ledger_user_id_created_at_idx ON spark_ledger (user_id, created_at DESC);
CREATE INDEX spark_ledger_ref_idx ON spark_ledger (ref_type, ref_id);

CREATE TRIGGER spark_ledger_set_updated_at
    BEFORE UPDATE ON spark_ledger
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- Passes (Brand Pass / Creator Pass) -------------------------------------------

CREATE TABLE passes (
    id         uuid        PRIMARY KEY,
    user_id    uuid        NOT NULL REFERENCES users (id),
    kind       text        NOT NULL,
    starts_at  timestamptz NOT NULL,
    ends_at    timestamptz NOT NULL,
    -- NULL for passes granted without a purchase (admin, seed data).
    order_id   uuid        REFERENCES orders (id),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),

    CONSTRAINT passes_kind_check CHECK (kind IN ('brand_pass', 'creator_pass')),
    CONSTRAINT passes_period_check CHECK (ends_at > starts_at)
);

CREATE INDEX passes_user_id_kind_ends_at_idx ON passes (user_id, kind, ends_at DESC);
CREATE INDEX passes_order_id_idx ON passes (order_id);

CREATE TRIGGER passes_set_updated_at
    BEFORE UPDATE ON passes
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();
