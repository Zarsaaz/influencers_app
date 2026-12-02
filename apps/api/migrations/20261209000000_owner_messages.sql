-- Owner console: messages the platform owner sends to a brand or creator (C11).
--
-- Every message is stored before it is sent, so there is a record (e.g. warnings before a
-- suspension) whether or not the email went out. `sent_to_email` is the address it was
-- sent to (NULL when the account had no verified email; cleared when the account is
-- deleted). `delivered` is true once the mailer accepted it; `error` says why not.

CREATE TABLE owner_messages (
    id            uuid        PRIMARY KEY,
    user_id       uuid        NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    kind          text        NOT NULL,
    subject       text        NOT NULL,
    body          text        NOT NULL,
    sent_to_email text,
    delivered     boolean     NOT NULL DEFAULT false,
    error         text,
    created_at    timestamptz NOT NULL DEFAULT now(),
    updated_at    timestamptz NOT NULL DEFAULT now(),

    CONSTRAINT owner_messages_kind_check CHECK (kind IN ('info', 'warning', 'final_warning')),
    CONSTRAINT owner_messages_subject_length CHECK (char_length(subject) BETWEEN 3 AND 120),
    CONSTRAINT owner_messages_body_length CHECK (char_length(body) BETWEEN 10 AND 5000),
    CONSTRAINT owner_messages_email_length CHECK (char_length(sent_to_email) <= 254),
    CONSTRAINT owner_messages_error_length CHECK (char_length(error) <= 500),
    CONSTRAINT owner_messages_delivered_without_error CHECK (NOT (delivered AND error IS NOT NULL))
);

CREATE INDEX owner_messages_user_id_created_at_idx ON owner_messages (user_id, created_at DESC);

CREATE TRIGGER owner_messages_set_updated_at
    BEFORE UPDATE ON owner_messages
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();
