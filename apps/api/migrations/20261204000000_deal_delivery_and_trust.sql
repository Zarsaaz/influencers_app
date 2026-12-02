-- C6 delivery, payment and trust (SPEC §4, §10): the disputed step's timestamp and the
-- indexes the payment reminders, pays-on-time score and ratings read.

-- When the deal was disputed (the deal room timeline shows the step).
ALTER TABLE deals ADD COLUMN disputed_at timestamptz;

-- `payment_reminders` (hourly): approved deals past `payment_due`.
CREATE INDEX deals_approved_payment_due_idx ON deals (payment_due)
    WHERE status = 'approved';

-- Pays-on-time: the brand's last 12 deals marked paid.
CREATE INDEX deals_brand_id_paid_marked_at_idx ON deals (brand_id, paid_marked_at DESC)
    WHERE paid_marked_at IS NOT NULL;

-- Completed deals per brand (public brand profile).
CREATE INDEX deals_brand_id_completed_idx ON deals (brand_id)
    WHERE status = 'completed';

-- Ratings aggregate `reviews` by reviewee (`reviews_reviewee_id_idx` already exists);
-- a review is always of the other party of its deal.
ALTER TABLE reviews
    ADD CONSTRAINT reviews_comment_not_blank CHECK (comment IS NULL OR btrim(comment) <> '');
