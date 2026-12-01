-- C5 offers, deals and chat: database guards (SPEC §3, §4, §10).

-- A deal takes its offer Spark at most once and refunds it at most once, even if the
-- expiry job and an API action race (the row lock already serializes them; this is
-- the backstop).
CREATE UNIQUE INDEX spark_ledger_deal_once_key
    ON spark_ledger (ref_id, reason)
    WHERE ref_type = 'deal' AND reason IN ('offer_hold', 'offer_refund');

-- Chat notifications are coalesced: at most one unread `new_message` notification per
-- deal (its link) per recipient. New messages update it instead of adding rows.
CREATE UNIQUE INDEX notifications_unread_new_message_key
    ON notifications (user_id, link)
    WHERE kind = 'new_message' AND read_at IS NULL;

