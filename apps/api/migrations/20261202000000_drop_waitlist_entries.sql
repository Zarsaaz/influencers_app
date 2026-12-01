-- The pre-launch waitlist is gone in v1: brands sign up directly and creators sign in
-- with Instagram. `citext` and `set_updated_at()` from the first migration stay.
DROP TABLE IF EXISTS waitlist_entries;
