-- Deals: campaigns, deals (offers), applications, chat messages and reviews (SPEC §3, §4).

-- Campaigns --------------------------------------------------------------------

CREATE TABLE campaigns (
    id                       uuid        PRIMARY KEY,
    brand_id                 uuid        NOT NULL REFERENCES users (id),
    title                    text        NOT NULL,
    description              text        NOT NULL,
    niche                    text        NOT NULL,
    -- NULL = any city.
    city                     text,
    compensation             text        NOT NULL,
    budget_per_creator_paisa bigint,
    -- `[{kind, count, notes?}]`, 1-10 items (validated in `domain`).
    deliverables             jsonb       NOT NULL,
    -- Asia/Karachi calendar date.
    deadline                 date        NOT NULL,
    status                   text        NOT NULL DEFAULT 'open',
    created_at               timestamptz NOT NULL DEFAULT now(),
    updated_at               timestamptz NOT NULL DEFAULT now(),

    CONSTRAINT campaigns_title_length CHECK (char_length(title) BETWEEN 3 AND 120),
    CONSTRAINT campaigns_description_length CHECK (char_length(description) BETWEEN 1 AND 4000),
    CONSTRAINT campaigns_niche_length CHECK (char_length(niche) <= 50),
    CONSTRAINT campaigns_city_length CHECK (char_length(city) <= 60),
    CONSTRAINT campaigns_compensation_check
        CHECK (compensation IN ('paid', 'barter', 'paid_plus_product')),
    -- Same money rule as deals: a positive budget unless it is a pure barter.
    -- (`IS NOT NULL` matters: a CHECK that evaluates to NULL passes.)
    CONSTRAINT campaigns_budget_matches_compensation CHECK (
        CASE compensation
            WHEN 'barter' THEN budget_per_creator_paisa IS NULL
            ELSE budget_per_creator_paisa IS NOT NULL AND budget_per_creator_paisa > 0
        END
    ),
    CONSTRAINT campaigns_deliverables_shape CHECK (
        jsonb_typeof(deliverables) = 'array'
        AND jsonb_array_length(deliverables) BETWEEN 1 AND 10
    ),
    CONSTRAINT campaigns_status_check CHECK (status IN ('open', 'closed'))
);

CREATE INDEX campaigns_brand_id_idx ON campaigns (brand_id, created_at DESC);
CREATE INDEX campaigns_status_created_at_idx ON campaigns (status, created_at DESC);

CREATE TRIGGER campaigns_set_updated_at
    BEFORE UPDATE ON campaigns
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- Deals ------------------------------------------------------------------------

CREATE TABLE deals (
    id                    uuid        PRIMARY KEY,
    brand_id              uuid        NOT NULL REFERENCES users (id),
    creator_id            uuid        NOT NULL REFERENCES users (id),
    campaign_id           uuid        REFERENCES campaigns (id),
    title                 text        NOT NULL,
    brief                 text        NOT NULL,
    -- `[{kind, count, notes?}]`, 1-10 items (validated in `domain`).
    deliverables          jsonb       NOT NULL,
    compensation          text        NOT NULL,
    amount_paisa          bigint,
    product_details       text,
    -- Asia/Karachi calendar dates.
    deadline              date        NOT NULL,
    payment_due           date        NOT NULL,
    status                text        NOT NULL DEFAULT 'offered',
    -- Offers expire 72h after creation.
    expires_at            timestamptz NOT NULL,
    post_url              text,
    post_verified         boolean     NOT NULL DEFAULT false,
    post_metrics          jsonb,
    revision_note         text,
    payment_reference     text,
    decline_reason        text,
    cancel_reason         text,
    dispute_reason        text,
    accepted_at           timestamptz,
    submitted_at          timestamptz,
    approved_at           timestamptz,
    paid_marked_at        timestamptz,
    completed_at          timestamptz,
    closed_at             timestamptz,
    -- At most one late-payment reminder per deal per day.
    last_late_reminder_on date,
    created_at            timestamptz NOT NULL DEFAULT now(),
    updated_at            timestamptz NOT NULL DEFAULT now(),

    CONSTRAINT deals_parties_differ CHECK (brand_id <> creator_id),
    CONSTRAINT deals_title_length CHECK (char_length(title) BETWEEN 3 AND 120),
    CONSTRAINT deals_brief_length CHECK (char_length(brief) BETWEEN 1 AND 4000),
    CONSTRAINT deals_deliverables_shape CHECK (
        jsonb_typeof(deliverables) = 'array'
        AND jsonb_array_length(deliverables) BETWEEN 1 AND 10
    ),
    CONSTRAINT deals_compensation_check
        CHECK (compensation IN ('paid', 'barter', 'paid_plus_product')),
    -- `amount_paisa > 0` for paid / paid_plus_product, NULL for barter.
    -- (`IS NOT NULL` matters: a CHECK that evaluates to NULL passes.)
    CONSTRAINT deals_amount_matches_compensation CHECK (
        CASE compensation
            WHEN 'barter' THEN amount_paisa IS NULL
            ELSE amount_paisa IS NOT NULL AND amount_paisa > 0
        END
    ),
    -- `product_details` is required for barter and paid_plus_product.
    CONSTRAINT deals_product_details_required CHECK (
        compensation = 'paid'
        OR (product_details IS NOT NULL AND btrim(product_details) <> '')
    ),
    CONSTRAINT deals_product_details_length CHECK (char_length(product_details) <= 1000),
    CONSTRAINT deals_payment_due_after_deadline CHECK (payment_due >= deadline),
    CONSTRAINT deals_status_check CHECK (
        status IN (
            'offered', 'accepted', 'submitted', 'approved', 'paid', 'completed',
            'declined', 'withdrawn', 'cancelled', 'expired', 'disputed'
        )
    ),
    CONSTRAINT deals_post_url_length CHECK (char_length(post_url) <= 500),
    CONSTRAINT deals_revision_note_length CHECK (char_length(revision_note) <= 1000),
    CONSTRAINT deals_payment_reference_length CHECK (char_length(payment_reference) <= 200),
    CONSTRAINT deals_decline_reason_length CHECK (char_length(decline_reason) <= 500),
    CONSTRAINT deals_cancel_reason_length CHECK (char_length(cancel_reason) <= 500),
    CONSTRAINT deals_dispute_reason_length CHECK (char_length(dispute_reason) <= 1000)
);

-- At most one open (`offered`) deal per brand -> creator pair.
CREATE UNIQUE INDEX deals_one_open_offer_idx ON deals (brand_id, creator_id)
    WHERE status = 'offered';
CREATE INDEX deals_brand_id_idx ON deals (brand_id, created_at DESC);
CREATE INDEX deals_creator_id_idx ON deals (creator_id, created_at DESC);
CREATE INDEX deals_campaign_id_idx ON deals (campaign_id);
-- Expiry job: `WHERE status = 'offered' AND expires_at < now()`.
CREATE INDEX deals_status_expires_at_idx ON deals (status, expires_at);

CREATE TRIGGER deals_set_updated_at
    BEFORE UPDATE ON deals
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- Campaign applications --------------------------------------------------------

CREATE TABLE applications (
    id          uuid        PRIMARY KEY,
    campaign_id uuid        NOT NULL REFERENCES campaigns (id),
    creator_id  uuid        NOT NULL REFERENCES users (id),
    pitch       text        NOT NULL,
    status      text        NOT NULL DEFAULT 'pending',
    -- The offer made from this application (status `converted`).
    deal_id     uuid        REFERENCES deals (id),
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),

    CONSTRAINT applications_campaign_id_creator_id_key UNIQUE (campaign_id, creator_id),
    CONSTRAINT applications_pitch_length CHECK (char_length(pitch) BETWEEN 1 AND 500),
    CONSTRAINT applications_status_check
        CHECK (status IN ('pending', 'shortlisted', 'rejected', 'converted')),
    CONSTRAINT applications_converted_has_deal CHECK (status <> 'converted' OR deal_id IS NOT NULL)
);

-- Also serves the monthly application quota (per creator, by month).
CREATE INDEX applications_creator_id_created_at_idx ON applications (creator_id, created_at);
CREATE INDEX applications_deal_id_idx ON applications (deal_id);

CREATE TRIGGER applications_set_updated_at
    BEFORE UPDATE ON applications
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- Deal chat --------------------------------------------------------------------

CREATE TABLE messages (
    id         uuid        PRIMARY KEY,
    deal_id    uuid        NOT NULL REFERENCES deals (id),
    sender_id  uuid        NOT NULL REFERENCES users (id),
    body       text        NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),

    CONSTRAINT messages_body_length CHECK (char_length(body) BETWEEN 1 AND 2000)
);

-- UUIDv7 ids are time-ordered, so `?after=<id>` pages by id.
CREATE INDEX messages_deal_id_id_idx ON messages (deal_id, id);
CREATE INDEX messages_sender_id_idx ON messages (sender_id);

CREATE TRIGGER messages_set_updated_at
    BEFORE UPDATE ON messages
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- Reviews ----------------------------------------------------------------------

CREATE TABLE reviews (
    id          uuid        PRIMARY KEY,
    deal_id     uuid        NOT NULL REFERENCES deals (id),
    reviewer_id uuid        NOT NULL REFERENCES users (id),
    reviewee_id uuid        NOT NULL REFERENCES users (id),
    rating      smallint    NOT NULL,
    comment     text,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),

    -- Once per side per deal.
    CONSTRAINT reviews_deal_id_reviewer_id_key UNIQUE (deal_id, reviewer_id),
    CONSTRAINT reviews_rating_range CHECK (rating BETWEEN 1 AND 5),
    CONSTRAINT reviews_comment_length CHECK (char_length(comment) <= 500),
    CONSTRAINT reviews_parties_differ CHECK (reviewer_id <> reviewee_id)
);

CREATE INDEX reviews_reviewer_id_idx ON reviews (reviewer_id);
CREATE INDEX reviews_reviewee_id_idx ON reviews (reviewee_id, created_at DESC);

CREATE TRIGGER reviews_set_updated_at
    BEFORE UPDATE ON reviews
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();
