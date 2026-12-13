# CollabSeal v1 SPEC

This is the single contract for v1. The backend (`apps/api`) and the web app (`apps/web`) both follow it. When the code and this file disagree, fix one of them in the same commit.

- `docs/PLAN.md` is the Roman Urdu overview for the owner.
- Conventions: `.claude/skills/axum-conventions`, `.claude/skills/security-checklist`, `.claude/skills/design-system`, `.claude/skills/impeccable`.
- **Refinement** notes mark decisions made while turning the plan into this spec.

## 0. Global rules

- **Money** is always integer **paisa** (`i64` in Rust, `BIGINT` in Postgres, `number` in JSON). Never floats. The UI shows PKR (`Rs 1,299`).
- **Time:** timestamps are `timestamptz`, serialized as RFC 3339 UTC. Calendar dates (`deadline`, `payment_due`) are `date` values in **Asia/Karachi**. "Monthly" quotas use the Asia/Karachi calendar month.
- **Ids** are UUIDv7, generated in Rust with `Uuid::now_v7()`.
- **Providers** (Instagram, payments) default to **mock**, so every flow works locally without real keys. `live` must fail fast at startup when its config is missing.
- **Pagination:** `?page=1&per_page=20` (1-based; `per_page` ≤ 50). Responses use `Page<T> = { items: T[], page, per_page, total }`.
- **Strings:** request text is trimmed, whitespace is collapsed (except multi-line fields such as `brief`, `bio` and `body`, which keep newlines), and control characters are rejected.

## 1. Roles and accounts

- **Brand:** email + password. Must verify email before sending offers, buying, or posting campaigns (error code `email_unverified`).
- **Creator:** signs in only via Instagram (Professional account: `BUSINESS` or `MEDIA_CREATOR`). Personal accounts are redirected to `/signin?error=ig_personal_account`, which explains how to switch to a free Creator account. Email is optional; it is needed for email notifications and must be verified when added.
- **Admin:** email + password, created by the `server create-admin --email … --password …` CLI. No public signup.
- **Statuses:**
  - `active`
  - `suspended`: each request on an open session gets 403 `account_suspended` and that session ends (so every device sees the notice once); sign-in returns 403 `account_suspended`; the user is hidden from discovery and public profiles (404). Unsuspending revokes every earlier session (`sessions_valid_after`).
- **Onboarding:** a creator is onboarded once `creator_profiles.onboarded_at` is set (niche, city and at least one rate, or `paid_only = false`). `Me.onboarding_complete` is `true` for brands and admins.

## 2. Sessions and security

- **Session token:**
  - Cookie `dp_session` holds a random 32-byte opaque token (base64url): `HttpOnly; Secure` (not Secure in development); `SameSite=Lax; Path=/`.
  - Redis stores `sess:{sha256(token)}` → `{user_id, role, created_at}`.
  - **Refinement:** Redis also keeps a set `user_sess:{user_id}` of that user's session hashes, so a password reset, password change or suspension can revoke all of them.
  - Idle TTL is 7 days (refreshed on use); absolute expiry is 30 days.
  - The token is rotated on sign-in and on password change.
  - Session lookup fails **closed**: if Redis is down, authenticated endpoints return 503 `service_unavailable`.
- **CSRF:** every non-GET `/api/v1/*` request (except provider callbacks and the dev-only mock pages) must carry an `Origin` (or `Referer`) equal to `APP_BASE_URL`, otherwise 403 `bad_origin`.
- **Passwords:** argon2id, 10–128 characters, rejected if they appear in a small embedded common-password list. Passwords are never trimmed; a single repeated character counts as common. Unknown emails are still checked against a dummy hash, so timing does not reveal which emails exist.
- **Password change:** a wrong `current_password` returns 422 `validation_failed` with a `current_password` field error (not 401, which would look like an expired session).
- **Suspended user with a live session:** any authenticated request returns 403 `account_suspended` and that session is deleted (a session already revoked for another reason stays a plain 401).
- **Email tokens** (verify/reset):
  - 32 random bytes; only the SHA-256 hash is stored
  - single use
  - verify lasts 24h, reset lasts 1h (**Refinement:** the security checklist says ≤ 1h; verification links get 24h on purpose, because they only confirm an address and grant no account access)
  - a reset revokes all of the user's sessions, and marks the email verified (the link proves the address works)
  - issuing a new token deletes older unused tokens of the same purpose, so only the newest link works
  - tokens are looked up by their SHA-256 digest through a unique index, so the app never compares secrets itself
- **CSRF scope:** the origin check also wraps unknown routes, so a POST without `Origin` to a missing path returns 403 `bad_origin`, not 404.
- **Security hardening (C9, from the security audit):**
  - Every argon2 hash/verify (signup, sign-in incl. the dummy verify, password change, reset, owner sign-in) runs behind a per-process semaphore (`ARGON2_MAX_CONCURRENCY`, default 3) in `spawn_blocking`; waiting more than 2 s → 503 `service_unavailable` with `Retry-After: 1`. `reset-password` looks the token up before hashing, so a bogus token costs no argon2 work.
  - `users.sessions_valid_after` is set whenever all sessions are revoked (reset, password change, unsuspension, account deletion, create-admin reset); `AuthUser` rejects older sessions even if Redis lost the `user_sess` set.
  - Admin sessions: 2 h idle, 12 h absolute. TOTP for admins is future work.
  - In staging/production the client's `X-Request-Id` is ignored and a fresh id is generated.
  - `sanitize_next` (API) and `safeNext` (web) reject dot segments, `//`, encoded `.`/`/`/`\`, backslashes and control characters.
  - Development/test mode refuses to start when `APP_BASE_URL`'s host is not local (`localhost`, `127.0.0.1`, `::1`, `*.localhost`, `*.test`).
- **Rate limits** (Redis, fixed window). Auth, payments and offers fail **closed**; chat fails open.

  | Action | Limit |
  |---|---|
  | Sign-in | 10 / 15 min per IP, 5 / 15 min per email + IP, 30 / 15 min per email (C9) |
  | Signup | 5 / hour per IP |
  | Forgot password | 3 / hour per email and 10 / hour per IP (C9) |
  | Reset password | 10 / 15 min per IP (C9) |
  | Verify email | 20 / 15 min per IP (C9) |
  | Resend verification | 3 / hour per user |
  | Password change | 5 / 15 min per user |
  | Instagram start | 30 / 10 min per IP |
  | Add creator email (`POST /me/email`) | 5 / hour per user |
  | Checkout | 20 / hour per user |
  | Payment return (`/payments/jazzcash/return`) | 60 / 10 min per IP (fails open) |
  | Post submit (Instagram verification) | 10 / 10 min per user |
  | Campaign creation | 10 / day per brand |
  | Campaign applications | 30 / hour per creator (plus the monthly quota) |
  | Reports | 10 / day per user |
  | Account deletion (`DELETE /me`) | 5 / hour per user |
  | Chat | 30 / min per user |
  | Offer creation | 20 / hour per brand |
  | Instagram refresh | 1 / 10 min per user |

- **Authorization:** every resource is scoped to the session user. Non-participants get 404, not 403. Role checks live in extractors (`AuthUser`, `BrandUser`, `CreatorUser`, `AdminUser`), never ad hoc in handlers.
- **Error codes** (problem+json `code`). Existing codes stay:
  - `validation_failed`, `invalid_json`, `invalid_body`, `bad_request`, `unsupported_media_type`, `payload_too_large`
  - `not_found`, `method_not_allowed`, `not_acceptable`, `request_timeout`, `rate_limited`, `service_unavailable`, `internal_error`

  New in v1:
  - `unauthenticated` (401). **Refinement:** this replaces the framework-level `unauthorized` code, so there is one 401 code.
  - `forbidden`, `email_unverified`, `account_suspended`, `bad_origin`, `pass_required` (403)
  - `insufficient_sparks` (402)
  - `invalid_state` (409, a deal action not allowed in the current status), `duplicate_open_offer` (409), `active_deals` (409, `DELETE /me` with open deals), `email_taken` (409, a creator adds an email that another account owns)
  - `creator_paid_only` (422), `post_not_verified` (422), `quota_exceeded` (429), `already_reviewed` (409), `already_applied` (409), `onboarding_required` (403), `duplicate_report` (409), `already_admin` (409)
  - `invalid_credentials` (401, wrong email or password; same response for unknown emails)
  - `invalid_token` (400, an expired, used or unknown email token)
  - `provider_unavailable` (503)

## 3. Data model

Postgres 17. Ids are UUIDv7 generated in Rust. Every table has `created_at` / `updated_at timestamptz` maintained by a trigger. Enums are `text` with `CHECK` constraints, so adding a value is a cheap migration.

```
users(id, role creator|brand|admin, email citext unique null, email_verified_at, password_hash null,
      status active|suspended, suspended_reason, last_login_at, deleted_at)
email_tokens(id, user_id, purpose verify|reset, token_hash bytea unique, expires_at, used_at)
instagram_accounts(user_id pk→users, ig_user_id unique, username citext unique, name, account_type,
      profile_picture_url, biography, followers_count, follows_count, media_count,
      access_token_enc bytea, token_expires_at, last_synced_at, sync_error)
ig_media(id text pk, user_id, permalink, media_type, thumbnail_url, caption, posted_at,
      like_count, comments_count, fetched_at)
ig_snapshots(user_id, taken_on date, followers_count, follows_count, media_count, avg_likes,
      avg_comments, engagement_rate numeric(6,3), realness smallint, pk(user_id, taken_on))
creator_profiles(user_id pk, display_name, niche, city, bio, rate_reel_paisa, rate_story_paisa,
      rate_post_paisa, paid_only bool, onboarded_at, realness smallint, realness_breakdown jsonb,
      engagement_rate numeric(6,3))
brand_profiles(user_id pk, brand_name, website, instagram_handle, city, industry, about, verified_at)
wallets(user_id pk, sparks int not null default 0 check (sparks >= 0))
spark_ledger(id, user_id, delta int, reason purchase|pass_grant|offer_hold|offer_refund|admin_adjust,
      ref_type, ref_id, note)
passes(id, user_id, kind brand_pass|creator_pass, starts_at, ends_at, order_id)
orders(id, user_id, product, amount_paisa bigint, method jazzcash|easypaisa|card,
      provider mock|jazzcash|easypaisa|card, status pending|paid|failed|cancelled,
      provider_txn_id unique null, paid_at, failure_reason)
payment_events(id, provider, order_id null, payload jsonb, signature_ok bool, received_at)
deals(id, brand_id, creator_id, campaign_id null, title, brief, deliverables jsonb,
      compensation paid|barter|paid_plus_product, amount_paisa null, product_details,
      deadline date, payment_due date, status, expires_at, post_url, post_verified bool,
      post_metrics jsonb, revision_note, payment_reference, decline_reason, cancel_reason,
      dispute_reason, accepted_at, submitted_at, approved_at, paid_marked_at, completed_at, closed_at,
      last_late_reminder_on date)
messages(id, deal_id, sender_id, body ≤2000)
notifications(id, user_id, kind, title, body, link, read_at)
reviews(id, deal_id, reviewer_id, reviewee_id, rating 1..5, comment ≤500, unique(deal_id, reviewer_id))
reports(id, reporter_id, target_user_id, deal_id null, reason fake_followers|non_payment|harassment|spam|other,
      details, status open|resolved|dismissed, resolution_note, resolved_by)
campaigns(id, brand_id, title, description, niche, city null, compensation, budget_per_creator_paisa,
      deliverables jsonb, deadline date, status open|closed)
applications(id, campaign_id, creator_id, pitch ≤500, status pending|shortlisted|rejected|converted,
      deal_id null, unique(campaign_id, creator_id))
audit_log(id, actor_id, action, target_type, target_id, meta jsonb)
```

**Refinements:** `users.deleted_at` (account anonymization), `deals.dispute_reason`, and `deals.last_late_reminder_on` (at most one late-payment email per deal per day).

**Schema choices (C1):**
- The `users` credentials CHECK lets an anonymized account (`deleted_at` set) drop its email and password.
- `ig_snapshots.avg_likes` / `avg_comments` are `numeric(12,2)`. `engagement_rate` is serialized as a JSON number (it is not money).
- Length limits not given above: bio ≤ 1000, deal title 3–120, brief ≤ 4000.
- Foreign keys to `users` cascade only for derived data; money, deal and audit rows restrict deletes.

**Constraints** (mirrored as `CHECK`s):
- `amount_paisa > 0` when `compensation` is `paid` or `paid_plus_product`, and `NULL` for `barter`.
- `product_details` is required for `barter` and `paid_plus_product`.
- `payment_due >= deadline`.
- `rating BETWEEN 1 AND 5`; text length limits as listed.
- Brands and admins must have an `email` and `password_hash`; creators must not have a `password_hash`.
- At most one open (`offered`) deal per `(brand_id, creator_id)`: a partial unique index.

**Indexes:** every foreign key, plus the discovery filters: `creator_profiles(niche)`, `creator_profiles(city)`, `instagram_accounts(followers_count)`, `creator_profiles(realness)`, `creator_profiles(engagement_rate)`. Also `deals(status, expires_at)` for the expiry job and `notifications(user_id, read_at)`.

**Ledger invariant:** `wallets.sparks` is a cached balance that always equals `SUM(spark_ledger.delta)` for the user. Every change writes the ledger row and updates the wallet in the same transaction. A test asserts the invariant after each Spark flow.

**Deliverables** (`jsonb`): `[{ kind: "reel"|"story"|"post"|"carousel", count: 1..10, notes?: string ≤200 }]`, 1–10 items.

## 4. Deal state machine

```
offered ──accept──▶ accepted ──submit──▶ submitted ──approve──▶ approved ──mark-paid──▶ paid ──confirm──▶ completed
   │                   │  ▲                  │
   │                   │  └─request-revision─┘
   ├─decline▶ declined ├─cancel(brand)▶ cancelled
   ├─withdraw(brand)▶ withdrawn
   └─72h job▶ expired

accepted | submitted | approved | paid ──dispute (either side)──▶ disputed ──admin resolve──▶ completed | cancelled
```

**Who can act**

| Action | Actor | From | To | Body |
|---|---|---|---|---|
| accept | creator | offered | accepted | - |
| decline | creator | offered | declined | `{reason?}` |
| withdraw | brand | offered | withdrawn | - |
| cancel | brand | accepted | cancelled | `{reason}` |
| submit | creator | accepted | submitted | `{post_url}` |
| request-revision | brand | submitted | accepted | `{note}` |
| approve | brand | submitted | approved | - |
| mark-paid | brand | approved | paid | `{reference?}` |
| confirm-payment | creator | paid | completed | - |
| dispute | either | accepted, submitted, approved, paid | disputed | `{reason}` |
| resolve (admin) | admin | disputed | completed or cancelled | `{status, note}` |

- Any action that is not allowed in the current status → 409 `invalid_state`. An action by the wrong role → 404 if the caller is not a participant, otherwise 409 `invalid_state`.
- **Refinement:** `request-revision` moves the deal back to `accepted` and sets `revision_note`; the deal room shows "Revision requested" while `revision_note` is set. The next `submit` clears it.
- **Refinement:** for `barter`, `mark-paid` means "product delivered"; `reference` is optional.
- Offers expire 72h after creation (`expires_at`).

**Sparks**
- Creating an offer takes 1 Spark from the brand's wallet (`offer_hold`) inside the same transaction. No Spark → 402 `insufficient_sparks`.
- `declined`, `withdrawn` and `expired` refund it (`offer_refund`).
- `accepted` keeps it spent. Later cancellations do not refund.

**Offer rules**
- A barter offer to a `paid_only` creator → 422 `creator_paid_only`.
- Only one open (`offered`) offer per brand→creator pair → 409 `duplicate_open_offer`.
- Offers to suspended or non-onboarded creators → 404.

**Chat and reviews**
- Chat is open from `accepted` onwards and is read-only after `completed`, `cancelled` or `disputed` (posting returns 409 `invalid_state`).
- Reviews open after `completed`, once per side.

**Pays-on-time score** (per brand, last 12 paid deals) = deals with `paid_marked_at::date ≤ payment_due` ÷ deals paid. Show "New" when the brand has fewer than 2 paid deals.

## 5. Real-ness score

A pure function in `domain` (unit-tested) that returns the score, a factor breakdown and human reasons.

**Inputs**
- Followers, follows, last ≤ 25 media (likes, comments, posted_at; ignore posts < 24h old), daily snapshots.

**Engagement rate** = mean((likes + comments) / followers) over the used posts, as a percentage.

**Factors** (each has a max; the total is clamped to 0–100):

| Factor | Max | How it scores |
|---|---|---|
| Engagement vs tier band | 40 | Tier bands: 2–5k → 4–8%, 5–20k → 3–6%, 20–50k → 2–4%, other → 1.5–3.5%. Below the band scales down linearly to 0 at ER 0; within → full; above the band up to 3× upper → full; above 3× upper → suspicious, 15 |
| Like consistency | 20 | Coefficient of variation of likes: 0.15–1.5 → full; < 0.15 (too uniform) → 5; > 1.5 (wild) → 10 |
| Comment quality proxy | 20 | Comments / likes: < 0.3% → 0 (suspicious); 0.3–1% → scales 8–20; 1–5% → 20; > 5% → 15 |
| Growth sanity | 20 | Largest single-day follower jump from snapshots: ≤ 10% → 20; > 10% loses points (20 → 0 at 50%). Fewer than 2 snapshots → 15 (neutral) |
| Follow ratio | penalty up to −10 | follows / followers > 1.5 → −5, > 3 → −10 |

- Fewer than 3 usable posts → score 50 with the reason "Not enough recent posts to judge".
- Always label the result "estimate". Show the reasons in the UI.

## 6. Products

Prices are in paisa. **The owner still has to confirm them.**

| id | What | Price |
|---|---|---|
| `spark_5` | 5 Sparks | 49 900 |
| `spark_15` | 15 Sparks | 119 900 |
| `brand_pass` | 30 days: advanced filters + campaigns + 10 Sparks granted | 129 900 |
| `creator_pass` | 30 days: 30 applications/month + search boost + analytics | 29 900 |

- Brands can buy `spark_5`, `spark_15` and `brand_pass`. Creators can buy `creator_pass`. Anything else → 403 `forbidden`.
- Buying a pass while one is active extends it by 30 days from its current `ends_at`.
- **Creator Pass search boost (Refinement):** when sorting by `realness` (the default), an active Creator Pass adds +10 to the sort key (not to the displayed score).

## 7. Payments

- **Interface:** `PaymentProvider` exposes:
  - `checkout(order) -> CheckoutAction { method: GET|POST, url, fields? }`. A POST action is rendered by the web app as an auto-submitting form.
  - `verify_callback(request) -> Outcome`
- **mock** (development default):
  - The checkout URL is `{APP_BASE_URL}/api/v1/dev/payments/{order_id}`: an HTML page showing amount + method with **Pay** / **Fail** buttons.
  - The page posts to a signed internal endpoint (HMAC of the order id with a key derived from `TOKEN_ENCRYPTION_KEY`) that marks the order and redirects to `/{role}/billing?order={id}`.
  - Disabled (404) unless `PAYMENT_PROVIDER=mock`.
- **jazzcash** (live, config-gated):
  - Hosted checkout (Page Redirection) with `pp_*` fields and `pp_SecureHash` = HMAC-SHA256 over the integrity salt + sorted values. Return URL: `POST /api/v1/payments/jazzcash/return`.
  - Verify the hash, amount and order id; `pp_ResponseCode == "000"` means paid.
  - Unit-test the hash. Mark it "needs sandbox verification" until tested with real sandbox credentials.
  - Config: `JAZZCASH_MERCHANT_ID`, `JAZZCASH_PASSWORD`, `JAZZCASH_INTEGRITY_SALT`, `JAZZCASH_ENDPOINT`.
- **easypaisa / card:** keep the provider slots but return 503 `provider_unavailable` until the owner provides merchant docs or an aggregator.
- **Refinement:** `PAYMENT_PROVIDER=mock|live`. In `live` mode, the method picks the provider (`jazzcash` → JazzCash; `easypaisa`/`card` → `provider_unavailable`).
- **As built (C4):**
  - JazzCash fields: `pp_Version=1.1`, `pp_TxnType=MWALLET`, `pp_Language=EN`, `pp_MerchantID`, `pp_Password`, `pp_TxnRefNo` and `pp_BillReference` (both a 20-char uppercase ref from the order id, because JazzCash limits them to 20 chars), `pp_Amount` (paisa), `pp_TxnCurrency=PKR`, `pp_TxnDateTime` (order time, Asia/Karachi, `yyyyMMddHHmmss`), `pp_TxnExpiryDateTime` (+1h), `pp_Description`, `pp_ReturnURL`, `ppmpf_1` (the full order id) and `pp_SecureHash`.
  - Hash: uppercase hex HMAC-SHA256 keyed with the integrity salt over `salt&v1&v2…`, the values being every non-empty field whose name starts with `pp` (incl. `ppmpf_*`, excl. `pp_SecureHash`), sorted by field name. **Needs sandbox verification with real credentials.**
  - Verification: constant-time hash check; order from `ppmpf_1`; ref and merchant id must match; non-PKR → failed; `000` → paid. `provider_txn_id = jazzcash_{ref}`. An unverifiable return gets 400 `bad_request` (no redirect). `pp_Password` is redacted in stored payloads (Page Redirection posts it from the browser by JazzCash's design).
  - Mock form signature: HMAC of the order id with a key derived from `TOKEN_ENCRYPTION_KEY` under the label `dealpakki/mock-payments/v1`; the form's amount must match the order.
  - A verified Paid outcome can also move a `failed` order to `paid` (a retry after a failure, or a late success).
  - Both ledger rows from an order (`purchase`, `pass_grant`) reference `('order', order_id)`, unique per reason. Extending a pass moves `ends_at` by 30 days and clears `reminded_at`.
  - `GET /billing/orders/{id}` returns the caller's order (the web polls it after the redirect). An unknown product or method gives 422; a product the role may not buy gives 403.
  - Notifications are written for `order_paid` and `pass_expiring`.
- **`PAYMENT_PROVIDER=off` (final):** a third mode (`mock|live|off`) for launching before a merchant account exists. It needs no JazzCash settings and is allowed in production. Checkout answers 503 `provider_unavailable` ("coming soon") for every method and creates no order; `GET /billing/summary` has `purchases_enabled: false`; the reconcile job does nothing; mock pages and the JazzCash return answer 404; admins can still grant Sparks. The web shows a "Payments are coming soon" panel and "Purchases open soon" on upsells.
- **As built (C9):** `PaymentProvider::inquire(order)`: a browser return that says "paid" is credited only after JazzCash's Status Inquiry API confirms it server to server (signed request, verified response hash, no redirects, 8 s timeout; `000` paid, `124`/`157` pending, other codes failed). Transport errors leave the order pending. The `payment_reconcile` job (every 10 min) inquires about orders pending > 5 min and cancels them after 24 h. `JAZZCASH_ENDPOINT` is required in live mode; a sandbox host is refused when deployed unless `ALLOW_JAZZCASH_SANDBOX=true`; `JAZZCASH_INQUIRY_ENDPOINT` defaults to the endpoint's host + `/ApplicationAPI/API/PaymentInquiry/Inquire`. Posts that fail signature verification are stored as metadata only (no payload, a reason) and purged after 30 days. **All of the inquiry details need sandbox verification.**
- **For every provider:**
  - Store the raw payload in `payment_events`.
  - Make paid transitions idempotent (unique `provider_txn_id`; an already-paid order is a no-op).
  - Credit Sparks or the pass in the same DB transaction that marks the order paid.
  - Never trust the browser redirect without verification.

## 8. Instagram

- **mock** (development default):
  - The authorize URL is `{APP_BASE_URL}/api/v1/dev/instagram/authorize?state…`: an HTML page to choose one of the demo personas or enter a username + follower count.
  - The callback receives a code that encodes the choice.
  - Profile and media are generated deterministically from the username (stable fake stats, about 25 posts). A persona can be a personal account, to test that path.
  - Mock post verification accepts any `https://www.instagram.com/p/…` or `/reel/…` permalink and records generated metrics.
- **live:** Instagram API with Instagram Login.
  - Authorize at `https://www.instagram.com/oauth/authorize` with scope `instagram_business_basic`.
  - Exchange the code at `https://api.instagram.com/oauth/access_token`.
  - Get a long-lived token via `graph.instagram.com/access_token?grant_type=ig_exchange_token`; refresh via `refresh_access_token` when < 7 days remain.
  - Profile: `/{ver}/me?fields=user_id,username,name,account_type,profile_picture_url,followers_count,follows_count,media_count,biography`.
  - Media: `/{ver}/me/media?fields=id,permalink,media_type,thumbnail_url,media_url,caption,timestamp,like_count,comments_count&limit=25`.
  - Post verification: the submitted permalink must match one of the creator's recent media.
  - Config: `INSTAGRAM_APP_ID`, `INSTAGRAM_APP_SECRET`, `INSTAGRAM_REDIRECT_URI`, `INSTAGRAM_GRAPH_VERSION`.
  - Test with `wiremock`.
- **OAuth `state`:** 32 random bytes in Redis for 10 minutes, single use, and carries `next`. **Refinement (C2):** the state is also set in a `dp_ig_state` cookie (HttpOnly, Lax, `Path=/api/v1/auth/instagram`, 10 min); the callback requires both to match, which blocks login CSRF.
- **Callback errors** redirect to `/signin?error=` with `ig_state`, `ig_denied` (the user cancelled on Instagram), `ig_failed`, `ig_personal_account` or `account_suspended`. Signing in with Instagram ends any previous session; Instagram is never linked to a brand or admin.
- **Token storage:** AES-256-GCM with `TOKEN_ENCRYPTION_KEY`, a random 96-bit nonce per value, stored as `nonce || ciphertext`. The user id is bound as associated data, so a ciphertext copied to another row does not decrypt.
- **Sync resilience:** if fetching media fails, login still succeeds; the profile and snapshot update and the problem is stored in `sync_error`. When snapshots have gaps, a follower jump is spread over the missing days before the growth factor scores it.
- **Config:** `INSTAGRAM_REDIRECT_URI` defaults to `{APP_BASE_URL}/api/v1/auth/instagram/callback`. Live mode requires the app id and secret, and an https redirect URI in deployed environments.
- **Mock safety:** a mock provider (Instagram or payments) in staging/production stops startup unless `ALLOW_MOCK_PROVIDERS=true`, and the callback refuses mock codes without the flag. With the flag (a demo deployment), the mock consent page and mock checkout are served as in development; the other dev routes (job triggers, deal time travel) stay 404 in deployed environments.
- **Profile updates (`PATCH /me/creator-profile`):** send `null` to clear `bio`; `niche` and `city` cannot be cleared; once onboarded, the profile must stay complete (else 422).

## 9. API

Prefix `/api/v1`. JSON in and out; problem+json errors; every endpoint is documented in OpenAPI (`/api/docs/openapi.json`).

**Auth**
- `POST /auth/brand/signup {email,password,brand_name}` → 201 `Me` + cookie (sends the verification email). An existing email → 409 `email_taken`.
- `POST /auth/signin {email,password}` → 200 `Me` + cookie. Wrong credentials → 401 `invalid_credentials`.
- `POST /auth/signout` → 204
- `POST /auth/verify-email {token}` → 204
- `POST /auth/resend-verification` → 202
- `POST /auth/forgot-password {email}` → 202 always
- `POST /auth/reset-password {token,password}` → 204
- `GET /auth/instagram/start?next=` → 302
- `GET /auth/instagram/callback` → 302 to `/creator/onboarding`, `/creator`, or `/signin?error=…`

**Me**
- `GET /me` → `Me {user, creator_profile, brand_profile, instagram, wallet {sparks}, passes[], onboarding_complete}`. Every key is always present (`null` when not applicable); `passes` lists only currently active passes.
- `PATCH /me/creator-profile`
- `PATCH /me/brand-profile`
- `POST /me/email {email}` (creator)
- `POST /me/password {current_password,new_password}`
- `POST /me/instagram/refresh` → 202
- `GET /me/creator-stats` (creator) → `{snapshots[] (last 90 days: taken_on, followers_count, engagement_rate, realness), realness_breakdown, recent_media[]}` for the dashboard chart (**Refinement**, C2)
- `DELETE /me` (anonymize; 409 `active_deals` if there are active deals). **As built:** brands send `{password}` (422 on `password` when wrong), creators `{confirm: "DELETE"}`; admins 403; any offered/accepted/submitted/approved/paid/disputed deal on either side → 409 `active_deals`. One transaction (user row locked): close the brand's open campaigns, set `deleted_at`, clear email/password, anonymize the profile ("Deleted account" / "Deleted brand"), delete all Instagram data (account row, media, snapshots), notifications and email tokens, set `sessions_valid_after`, audit `user.delete` (actor = the user); then revoke sessions, 204, clear the cookie. Counterparties keep deals, messages, reviews and ledger rows showing "Deleted account". A later Instagram login with the same account creates a fresh account. Offer creation locks the creator row `FOR SHARE`, so an offer and a deletion cannot cross.

**Options**
- `GET /options` → `{niches[], cities[], products[], deliverable_kinds[]}` (public)

**Creators**
- `GET /creators?niche&city&min_followers&max_followers&min_er&min_realness&paid_only&q&sort=realness|followers|er|newest&page&per_page≤50` (brand only; `min_er`/`min_realness` need Brand Pass, else 403 `pass_required`) → `Page<CreatorCard>`
  - **Refinements (C3):** brands do not need a verified email to browse. Validation runs before the pass check. `paid_only=true` → paid-only creators, `paid_only=false` → creators who also accept barter. `newest` sorts by `onboarded_at` desc. Ties break on user id desc. Empty params are ignored; a repeated param → 400 `bad_request`; `page` ≤ 10 000; `q` ≤ 100 chars. `boosted` is `true` only for `sort=realness` with an active Creator Pass.
  - `CreatorCard = {username, display_name, niche, city, profile_picture_url, followers_count, engagement_rate, realness, band, paid_only, rates, top_reasons[≤2] {key, text, tone, value}, recent_thumbnails[≤3] {id, thumbnail_url}, boosted}`.
- `GET /creators/{username}` → `CreatorProfile` (public: rates are shown only to signed-in brands). `CreatorMedia = {id, permalink, thumbnail_url, media_type, caption, like_count, comments_count, posted_at}`.
- `PATCH /me/brand-profile`: `brand_name` cannot be cleared; `null` or an empty string clears optional fields. A bare website (`chai.pk`) gets `https://`; the Instagram handle is stored lowercase without `@`. `industry` comes from `/options` `industries`.

**Deals**
- `POST /deals OfferInput` (brand) → 201 `Deal`
- `GET /deals?status&page` (scoped to the caller) → `Page<DealSummary>`
- `GET /deals/{id}` → `Deal`
- `POST /deals/{id}/{accept|decline|withdraw|cancel|submit|request-revision|approve|mark-paid|confirm-payment|dispute}` with small bodies where needed (`reason`, `post_url`, `note`, `reference`) → 200 `Deal`
- `GET /deals/{id}/messages?after=` and `POST /deals/{id}/messages {body}`
- **As built (C5):**
  - `GET /deals?status=a,b` takes a comma-separated status list; scoping follows the caller's role (no `role_view`), newest `last_activity_at` (latest status change or message) first.
  - Admins get 403 `forbidden` on `/deals` endpoints (moderation goes through `/admin`).
  - An `offered` deal past `expires_at` that the job has not closed yet returns 409 `invalid_state` for every action and shows no `allowed_actions`.
  - `product_details` on a `paid` offer → 422. `closed_at` is set on every terminal status.
  - `Deal` adds `viewer_role` and `creator.id`; `DealSummary` carries `allowed_actions` and `last_activity_at`; `timeline` is `[{status, at}]`, oldest first. `allowed_actions` lists only actions the API serves, in URL (kebab-case) form.
  - Messages: `GET` returns `{items, has_more}` (limit ≤ 100, default 50, oldest first after the cursor; the cursor is a message id or RFC 3339 time).
  - Notification kinds: `offer_received`, `offer_accepted`, `offer_declined`, `offer_withdrawn`, `offer_expired` (both sides), `deal_cancelled`, `new_message`, `order_paid`, `pass_expiring`. Unread `new_message` notifications coalesce per deal (one row, text and time refreshed).
  - A deal holds its Spark once and refunds at most once (unique ledger index per deal and reason).
- **As built (C6):**
  - `submit {post_url}` stores the canonical `https://www.instagram.com/{p|reel}/{code}/` (http, no scheme, the `m.` host, a username segment, `/reels/` and `?igsh=` are accepted; `/tv/` and stories are rejected). Not found on the creator's account → 422 `post_not_verified`; Instagram down or no usable token → 503 `provider_unavailable`. Verification runs outside the row lock (404/409 are checked before and again inside the lock). 10 submits / 10 min per user (fails closed). `post_metrics` is typed: `{media_id, media_type, likes, comments, posted_at, fetched_at, thumbnail_url}`.
  - `request-revision {note ≤1000}`, `approve`, `mark-paid {reference? ≤200}` (send `{}` when empty), `confirm-payment`, `dispute {reason ≤1000}` (sets `disputed_at`; notifies the other side, no email).
  - `POST /deals/{id}/review` → 201 `Review {id, rating, comment, reviewer_role, created_at}`; before `completed` → 409 `invalid_state`; twice → 409 `already_reviewed`. Body validation (422) runs before 404/409, like other action bodies.
  - `Deal` adds `disputed_at`, `reviews[]`, `can_review`, and `rating {average (1 decimal) | null, count}` on both parties. `rating` is also on `CreatorProfile`, `CreatorCard` and both `DealSummary` parties; `DealSummary` adds `revision_requested` and `brand.pays_on_time`.
  - `GET /deals/counts` → `{offers, active, closed}`.
  - `GET /brands/{id}` (signed-in brands and creators; admins 403) → `{id, brand_name, verified, city, industry, website, instagram_handle, about, pays_on_time, rating, completed_deals, member_since, recent_reviews[≤5]}`.
  - `GET /me/earnings` (creator) → `{completed_deals, earned_paisa, pending_paisa, barter_completed, by_month[6]}`.
  - Dev only: `POST /dev/deals/{id}/backdate-payment-due` (sets `payment_due` to yesterday for e2e).
  - Notifications carry optional `params` (`deal_title, other_party, amount_paisa, compensation, date, text, reference, rating, days_late, product`) so the web can render Roman Urdu bodies. New kinds: `deliverable_submitted, revision_requested, deliverable_approved, payment_marked, payment_late, payment_reminder_sent, deal_completed, review_received, deal_disputed`.
  - Money text everywhere (emails, notifications, validation messages, mock pages) shows whole rupees (`Rs 20,000`), with paisa only when non-zero.
  - A payment reminder sets `last_late_reminder_on`, which bumps the deal's `last_activity_at`.
- `POST /deals/{id}/review {rating,comment}`

**Campaigns**
- `GET /campaigns` (creator: open; brand: own)
- `POST /campaigns` (brand with Brand Pass)
- `GET /campaigns/{id}`
- `PATCH /campaigns/{id}`
- `POST /campaigns/{id}/applications {pitch}` (creator; monthly quota → 429 `quota_exceeded`)
- `GET /campaigns/{id}/applications`
- `POST /applications/{id}/{shortlist|reject}`
- `POST /applications/{id}/offer OfferInput` (takes 1 Spark, like `POST /deals`)
- `GET /me/applications`
- **As built (C7):**
  - Admins get 403 on campaign endpoints. Creators see campaigns that are open, not past their deadline (the deadline day counts) and from an active brand; brands see all of their own with `applicant_counts {pending, shortlisted, rejected, converted}`. Filters `niche, city, q, sort=newest|deadline, status` (status for brands only); a `city` filter also returns "any city" campaigns; `q` searches title and description (and brand name for creators).
  - `Campaign = {id, brand {id, brand_name, verified, pays_on_time, rating}, title, description, niche, city, compensation, budget_per_creator_paisa, deliverables, deadline, status, is_open, created_at, applicant_counts (owner) , has_applied, my_application_status, my_application (creator)}`.
  - `POST /campaigns` needs a verified email, then an active Brand Pass (checked before body validation); 10 per day per brand. The pass is checked only on create and reopen: an expired pass does not close campaigns, and owners can still review applicants and send offers.
  - `PATCH`: editing content needs the campaign open (409 `invalid_state` otherwise, unless the same request reopens it); reopening needs a deadline ≥ today (422 on `deadline`) and an active pass.
  - Applying: onboarded creators only (403 `onboarding_required`); 409 `invalid_state` when closed or past the deadline; 409 `already_applied` (checked before the quota); 429 `quota_exceeded` (detail has the limit and reset date); 30 per hour per creator. Concurrent applies cannot exceed the quota (advisory lock).
  - `Application = {id, campaign_id, status, pitch, deal_id, allowed_actions[shortlist|reject|offer] (owner), creator {id, username, display_name, profile_picture_url, followers_count, engagement_rate, realness, band, niche, city, paid_only, rates, rating}, created_at, updated_at}`. `converted` is final even if the offer is later declined or expires.
  - `POST /applications/{id}/offer` always targets the applicant (`creator_username` is overridden) and runs the same offer path and rules as `POST /deals` (shared 20/hour limit); the application becomes `converted` in the same transaction, or stays unchanged when the offer fails.
  - `GET /me/applications` → `{items, page, per_page, total, quota {used, limit, resets_on}}`; `used` counts this Asia/Karachi month's applications in any status; `limit` is 5, or 30 with a Creator Pass.
  - New notification kinds `application_received`, `application_shortlisted`, `application_rejected`; the `campaign_title` param also appears on offers that come from an application. No emails for application events.

**Billing**
- `GET /billing/summary` → `{sparks, passes[], products[], purchases_enabled}`
- `POST /billing/checkout {product,method}` → `{order_id, action: CheckoutAction}`
- `GET /billing/orders`
- `GET /billing/ledger`
- `POST /payments/jazzcash/return`
- Dev only (404 outside development): `GET /dev/payments/{order_id}`, `POST /dev/payments/{order_id}/complete`, `GET /dev/instagram/authorize`, `POST /dev/jobs/{job}/run`, `POST /dev/deals/{id}/force-expire`

**Notifications**
- `GET /notifications?unread_only&page`
- `GET /notifications/unread-count`
- `POST /notifications/read {ids?|all?}`

**Reports**
- `POST /reports {target_user_id, deal_id?, reason, details}`

**Admin**
- `GET /admin/stats`
- `GET /admin/users?q&role&status&page`
- `POST /admin/users/{id}/{suspend|unsuspend}`
- `POST /admin/brands/{id}/verify`
- `POST /admin/users/{id}/sparks {delta,note}`
- `GET /admin/reports?status`
- `POST /admin/reports/{id}/resolve {status,note}`
- `GET /admin/orders`
- `GET /admin/deals?status`
- `POST /admin/deals/{id}/resolve {status: completed|cancelled, note}` (**Refinement:** closes a disputed deal)
- **As built (C8):**
  - `POST /reports {target_user_id, deal_id?, reason, details 10–2000}` → 201 `Report {id, target_user_id, deal_id, reason, details, status, created_at}`. Reporting yourself, an admin, an unknown or deleted account, or a deal the target is not part of → 422; a deal that is not the reporter's → 404; one open report per (reporter, target, deal) → 409 `duplicate_report`; 10 per day per user. Admins and suspended users get 403.
  - Every `/admin/*` route: 401 anonymous, 403 for brands and creators. Every admin write records `audit_log` in the same transaction (`user.suspend`, `user.unsuspend`, `brand.verify`, `brand.unverify`, `sparks.adjust`, `report.resolve`, `deal.resolve`); filing a report records `report.create`.
  - Extra endpoints: `GET /admin/users/{id}` (detail with profiles, passes, deal counts, reports by/against, recent audit), `POST /admin/brands/{id}/unverify`, `GET /admin/deals/{id}` (`{deal, messages_count, reports, can_resolve}`), `GET /admin/audit?actor&action&target_type&target_id` (`action` matches exactly or by prefix). Extra filters: `verified` on users; `reporter_id`, `target_user_id`, `deal_id` on reports; `user_id` on orders and deals.
  - Parties appear as `UserRef {id, role, display, email, username, status, deleted}`.
  - Suspend: you cannot suspend yourself or another admin (409); suspension revokes nothing (each open session gets the 403 notice once), unsuspension revokes every earlier session; the user's deals stay as they are while the user is hidden from discovery, profiles, campaign lists and offers.
  - Sparks adjust: brands only (422 otherwise), `|delta| ≤ 1000`, below zero → 409 `insufficient_sparks` (the offer path keeps 402).
  - Verifying an already verified brand (or unverifying an unverified one) is a 200 no-op without an audit row.
  - Dispute resolution (actor Admin, no Spark movement): `completed` sets `completed_at`/`closed_at` and opens reviews; `cancelled` sets `closed_at` and copies the note into `cancel_reason`. Both parties get a notification and, with a verified email, a "Dispute resolved" email.
  - Notification kinds: `brand_verified`, `report_resolved`, `report_dismissed` (the admin's note is not shown to the reporter), `dispute_resolved_completed`, `dispute_resolved_cancelled`.
  - `create-admin` pings Redis first and revokes the admin's sessions on a password reset.
  - Also added in C8: `GET /applications/{id}` (owner with `allowed_actions`, applicant without), `campaigns.product_details` (≤ 500, required for barter / paid + product, rejected for paid), and `id` on `CreatorProfile` and `CreatorCard`.
  - OpenAPI operationIds are unique (admin handlers use an `admin_` prefix); a test enforces it.

The web app generates TS types from the OpenAPI spec (`openapi-typescript` → `src/lib/api/schema.d.ts`, script `pnpm gen:api`) and calls the API with `openapi-fetch`. No hand-written duplicate types.

## 10. Background jobs

In-process tokio tasks. Each run is guarded by `pg_try_advisory_lock`, so multiple API instances are safe. Each job is also a plain async function, so tests and the dev `POST /dev/jobs/{job}/run` endpoint can call it directly.

- **Every 1 min (`expire_offers`):** expire `offered` deals past `expires_at`: refund the Spark and notify both sides.
- **Hourly (`payment_reminders`):** payment-late reminders for `approved` deals past `payment_due`, at most one email per deal per day.
- **Every 6 h (`instagram_sync`):** Instagram sync for accounts last synced > 24h ago: snapshot, recompute Real-ness, refresh tokens.
- **Daily (`pass_reminders`):** pass-expiry reminders (3 days before).
- **Every 10 min (`payment_reconcile`, C9):** confirm or cancel pending JazzCash orders via the Status Inquiry API.
- **Every 15 min (`traffic_rollup`) and daily (`retention`), C10:** see §17.

## 11. Emails

lettre; Mailpit in development; each email has an English and a Roman Urdu body.

- Verify email; reset password.
- Offer received (creator, if email is verified); offer accepted, declined or expired (brand).
- Deliverable submitted (brand); revision requested and approved (creator).
- Payment marked (creator); payment late (brand).
- Deal completed (both); review received.
- Pass expiring.

Every email event also creates an in-app notification.

## 12. Web app routes

- **Public:**
  - `/` (landing; CTAs → `/signup?role=`; nav shows Dashboard when signed in)
  - `/signin`, `/signup`, `/verify-email`, `/forgot-password`, `/reset-password`
  - `/c/[username]` (public media kit), `/privacy`, `/terms`, `/data-deletion`, `/design` (legal pages in EN + Roman Urdu; contact from `NEXT_PUBLIC_SUPPORT_EMAIL`; `/?deleted=1` shows the account-deleted confirmation)
- **Creator:**
  - `/creator` (dashboard: Real-ness card, stats trend chart from snapshots, offers inbox, active deals, earnings summary)
  - `/creator/onboarding`, `/creator/offers`, `/creator/deals/[id]`
  - `/creator/campaigns`, `/creator/campaigns/[id]`
  - `/creator/profile`, `/creator/billing`
- **Brand:**
  - `/brand` (dashboard: Sparks balance + buy CTA, offers awaiting reply with countdown, active deals, recommended creators)
  - `/brand/discover` (grid + swipe), `/brand/creators/[username]`, `/brand/offers/new`
  - `/brand/deals`, `/brand/deals/[id]`
  - `/brand/campaigns`, `/brand/campaigns/new`, `/brand/campaigns/[id]`, `/brand/campaigns/[id]/offer?application=` (**Refinement, C7:** the offer composer prefilled from the campaign, sending through `POST /applications/{id}/offer`)
  - `/brand/billing`, `/brand/profile`
- **Shared:** `/notifications`, `/settings` (email, password, theme, language, delete account)
- **Admin:** `/admin`, `/admin/users`, `/admin/users/[id]`, `/admin/brands`, `/admin/reports`, `/admin/orders`, `/admin/deals`, `/admin/deals/[id]`, `/admin/audit` (**Refinement, C8:** user and deal detail pages and the audit log; **UI round:** `/admin/brands` became `/admin/verification` (brands waiting for the badge first, with a checklist; the old path redirects) and `/admin/disputes` lists disputed deals with Resolve in place)
- **Guards:**
  - `proxy.ts` redirects anyone without `dp_session` away from `/creator|/brand|/admin|/notifications|/settings` to `/signin?next=`.
  - Layouts fetch `/me` server-side (forwarding the cookie to `API_INTERNAL_URL`) and redirect on a role mismatch or incomplete onboarding.
  - **Refinement (C1):** signed-in users on `/signin` or `/signup` are redirected by the page after a real `/me` check, not by `proxy.ts`. The proxy only sees the cookie, so a stale cookie would cause a redirect loop.
  - The top-bar Sparks pill is shown to brands only (creators cannot buy Sparks).
- **Security headers (C9):** `proxy.ts` sets a per-request nonce CSP: `default-src 'self'`; `script-src 'self' 'nonce-…' 'strict-dynamic'` (plus `'unsafe-eval'` and the HMR websocket in development only); `style-src 'self' 'unsafe-inline'` (motion and CSS variables use inline style attributes); `img-src 'self' data: blob:` + picsum (mock) + `*.cdninstagram.com` / `*.fbcdn.net`; `form-action 'self'` + the JazzCash hosts (kept in sync with the checkout allowlist); `frame-ancestors 'none'`; `base-uri 'self'`; `object-src 'none'`; `upgrade-insecure-requests` when the site URL is https. `safeNext` rejects anything that resolves off-site (`//`, `/\`, dot-segment tricks, control characters); checkout redirects go only to the app's mock page or the JazzCash hosts.
- **Client data:** TanStack Query with optimistic updates for chat and notifications. Chat polls every 4s while the deal room is open.
- **UI rules:** app screens are "Operate" mode in impeccable terms: same tokens, solid boxes, calmer motion, dense but readable tables, empty/loading/error states everywhere. All strings live in `src/i18n` (en + ur).

## 13. Dev tooling

- `cargo run -p server -- create-admin --email --password`
- `cargo run -p server -- seed-demo` (development, or a demo deployment). It creates:
  - 12 demo creators (mock Instagram) across niches and cities
  - 4 demo brands (`brand1@demo.pk` … `brand4@demo.pk`, password `DealPakki-demo-1`) with Sparks
  - deals in every status, messages, reviews and one open report
  - an admin from `ADMIN_EMAIL`/`ADMIN_PASSWORD`

  Print the credentials at the end. Re-running it is a no-op when the demo data exists. It needs `INSTAGRAM_PROVIDER=mock`, and either `APP_ENV=development` or a staging/production demo deployment (`ALLOW_MOCK_PROVIDERS=true`) whose `ADMIN_PASSWORD` is not the development default. `infra/docker-compose.dokploy.yml` runs it on every deploy when `SEED_DEMO_DATA=true` (DEPLOY.md §19).
  - **As built (C3):** brand1 "Noor Threads" (20 Sparks incl. 10 from an active Brand Pass, admin-verified), brand2 "Masala Box" (5 Sparks), brand3 "Byte Bazaar" (0 Sparks), brand4 "Glow Lab" (20 Sparks, no deals yet: a clean slate for trying the flows); 12 creators with 31 days of snapshots, two with an active Creator Pass and two with weak Real-ness; admin `ADMIN_EMAIL`/`ADMIN_PASSWORD` (dev defaults `admin@demo.pk` / `DealPakki-admin-1`), read by the CLI straight from the environment. Seeded creators continue on the mock Instagram page by entering the same username. Later phases append deals, messages, reviews and reports inside the same transaction.
- The `/local-up` skill runs `seed-demo` once on a fresh database and prints the demo logins.

## 14. Production deploy (C9)

- **Images:**
  - `apps/api/Dockerfile`: cargo-chef multi-stage, `SQLX_OFFLINE=true`, slim non-root runtime, healthcheck
  - `apps/web/Dockerfile`: Next standalone build, non-root
- **Compose:** `infra/docker-compose.prod.yml` with postgres (volume + daily `pg_dump` sidecar), redis, api, web and caddy (automatic HTTPS; `/api/*` → api, everything else → web).
- **Guide:** `docs/DEPLOY.md` covers:
  - VPS requirements and the env var list
  - secrets, the SMTP provider, DNS
  - backups/restore, upgrades/migrations, logs
- **Production config:**
  - `APP_ENV=production` forces Secure cookies, HSTS and real SMTP
  - the dev placeholder key is rejected
  - mock providers are refused unless explicitly allowed (`ALLOW_MOCK_PROVIDERS=true`)
- **As built (C9):**
  - `apps/api/Dockerfile` (cargo-chef, release, `SQLX_OFFLINE=true`, Debian bookworm-slim, uid 10001, ~158 MB) with a hidden `server healthcheck` subcommand as the container health check; `server migrate` runs as a one-off `migrate` service before the API (`RUN_MIGRATIONS=false` in production).
  - `apps/web/Dockerfile` (Next `output: "standalone"`, `node:22-bookworm-slim`, user `node`); `NEXT_PUBLIC_SITE_URL` is a build arg.
  - `infra/docker-compose.prod.yml`: `edge` + `internal` networks (internal has no internet), only Caddy publishes 80/443 (+443/udp); Redis with a password and `maxmemory-policy noeviction` (so security state is never evicted); memory limits (api 768 MB for argon2 headroom) and log rotation on every service; a `backup` sidecar after `migrate` keeps 14 daily gzipped dumps (22:00 UTC). Variables come from a gitignored `.env.production` (`.env.production.example` documents them).
  - `infra/Caddyfile`: automatic HTTPS, HSTS (replaces Next's), no `Server` header, 2 MB body cap, client `X-Forwarded-For` replaced, and no access log on purpose (one-time tokens travel in query strings).
  - Production config also requires an https `APP_BASE_URL` and SMTP TLS (both with a loopback exception for local tests).
  - In production, `create-admin` runs as `docker compose … run --rm --no-deps api create-admin`, and `platform-admin-hash` as `docker run --rm <api image> platform-admin-hash`.
  - CI builds both images on pushes to `main` (buildx with the GitHub Actions cache) and validates the prod compose file.

## 15. Tests

- **Backend:** integration tests for every endpoint, covering:
  - the happy path
  - validation
  - authorization (another user gets 404)
  - state-machine guards (409)
  - rate limits
  - idempotent payments
  - the expiry job refunding Sparks

  Unit tests for Real-ness, hashing and token encryption.
- **E2E (Playwright, `apps/web/e2e`, `pnpm e2e` against the local stack):**
  1. Brand signup → verify via the Mailpit API → buy `spark_5` via mock checkout → discover → send offer.
  2. Creator mock Instagram login → onboarding → accept → chat → submit → brand approve → mark paid → creator confirm → both review.
  3. An offer expires and its Spark is refunded (dev `force-expire` + job trigger).
  4. Admin suspends a user.
- **Visual:** screenshots of key screens in both themes, both languages, desktop + phone; `impeccable detect` shows 0 findings.

## 16. Owner-only tasks (Phase D)

Claude reminds, but does not block on these:
1. **Meta Developer app** (Instagram API with Instagram Login): App ID/secret, redirect URI `https://<domain>/api/v1/auth/instagram/callback`, Business Verification + App Review.
2. **Payments:** JazzCash sandbox merchant credentials; Easypaisa merchant docs or one aggregator for wallets + cards; a registered business and bank account.
3. **Domain + hosting** (VPS) and an **SMTP provider**.
4. **Confirm the Sparks prices** (§6).

## 17. Platform owner console (C10)

A private, read-only console for the platform owner, separate from the moderation admins of §1/C8. Built before C9, so C9's security review and e2e tests cover it.

**Identity (env only, no database row)**
- `PLATFORM_ADMIN_EMAIL_HASH`: hex SHA-256 of the normalized (trimmed, lowercased) email.
- `PLATFORM_ADMIN_PASSWORD_HASH`: argon2id PHC string of the password (≥ 14 chars, same common-password rules).
- `cargo run -p server -- platform-admin-hash --email … --password …` prints both env lines. The owner runs it for their own Gmail and puts the output in the production secret manager.
- `.env.example` carries dev-only hashes for `owner@demo.pk` / `DealPakki-owner-1`. In staging/production, startup refuses those dev hashes. If the vars are unset, the console is disabled (every console route 404s).

**Sign-in and session**
- Page `/owner/signin` → `POST /api/v1/platform/signin {email, password}`: constant-time email-hash compare, argon2 verify (dummy verify on a wrong email), generic 401 `invalid_credentials`. Rate limits (fail closed): 5 / 15 min per IP and 20 / hour overall.
- Separate cookie `dp_owner` (HttpOnly; Secure when deployed; `SameSite=Strict`; Path=/), Redis `owner_sess:{sha256}` with 30-min idle and 12-h absolute expiry. It is independent of `dp_session`, so a user session can never reach the console. `POST /api/v1/platform/signout`.
- Every `/api/v1/platform/*` route requires the owner session (401 otherwise), responds `Cache-Control: no-store`, and is CSRF-checked like the rest of the API. Each sign-in (success or failure) writes `audit_log`.

**Dashboard (`/owner`, its own minimal layout, read-only)**
1. **Overview:** users (total, by role, new today/7d/30d, verified, suspended), daily active users, revenue (today/7d/30d/all-time), offers sent and accept rate, deals by status, Sparks issued vs spent, live API health.
2. **Money:** daily revenue chart (paid orders by Asia/Karachi date), revenue by product and by method, failed-order rate, latest orders, active passes.
3. **Users:** signups per day by role, latest signups.
4. **Traffic:** page views and unique visitors per hour/day (7/30 days), top pages, API requests per hour, 4xx/5xx rate, p95 latency, top endpoints, rate-limited requests.
5. **Activity:** a feed of recent events (signups, offers, accepts, payments, admin actions) from `audit_log` plus the domain tables, filterable by kind.
6. **Logs:** recent WARN/ERROR application logs with request id, filter by level, text search.
7. **System:** DB/Redis health, background job last runs and results, version and uptime.

**Traffic collection, cheap by design (the server must never slow down because of analytics)**
- **API requests:** a middleware updates in-memory atomic counters per minute × route template (the matched path, never raw URLs) × status class, plus latency buckets. A background task flushes them to Redis every 60 s in one pipelined batch. The request path does **no** Redis or DB call for analytics.
- **Page views:** the web app sends **one** `navigator.sendBeacon` per page navigation to `POST /api/v1/t {path}`, with the route pattern only (no query string, no PII). It is skipped for prefetches and bots, and deduplicated client-side: the same path in the same tab within 30 min is not sent again. The endpoint writes nothing to Postgres: one Redis pipeline (`HINCRBY` page counter + `PFADD` into a daily HyperLogLog), rate limited 60/min per IP (over the limit, events are silently dropped), and returns 204.
- **Visitor identity:** HMAC(daily rotating salt, IP + User-Agent). Raw IPs are never stored. Signed-in users also go into a daily-active HyperLogLog by user id.
- **Rollups:** an hourly job (advisory lock) moves Redis minute counters and daily HLL counts into Postgres (`traffic_hourly`, `traffic_daily`). Redis minute keys expire after 48 h. Hourly rows are kept 13 months.
- **Dashboard reads** come only from rollups and cheap aggregate queries, cached in Redis for 60 s. The dashboard refreshes at most every 60 s, and only while its tab is visible.

**Logs:** a tracing layer copies WARN and ERROR events (level, target, message, request id, fields with secrets redacted) into a bounded in-process queue. A background task batch-inserts them into `app_logs` every few seconds (dropping, never blocking, when the queue is full). A daily job deletes rows older than 7 days. Job runs are recorded in `job_runs`.

**New tables (migration in C10):** `traffic_hourly(hour, kind api|page, key, status_class null, count, latency_ms_sum, latency_buckets)`, `traffic_daily(day, kind visitors|dau|page_views, count)`, `app_logs(id, at, level, target, message, request_id, fields jsonb)`, `job_runs(id, job, started_at, finished_at, ok, report jsonb)`.

**API (`/api/v1/platform`, owner only):** `POST signin`, `POST signout`, `GET me`, `GET overview`, `GET money?range`, `GET users?range`, `GET traffic?range&granularity`, `GET activity?kind&page`, `GET logs?level&q&page`, `GET system`. Public: `POST /api/v1/t` (page-view beacon).

**As built (C10):**
- Routes are `/owner/signin` and `/owner`, `/owner/{money,users,traffic,activity,logs,system}` (noindex, `X-Robots-Tag`), guarded by `proxy.ts` (cookie) and a server-side `GET /platform/me`.
- Sign-in returns `{signed_in, expires_at, idle_timeout_secs}`; signout is 204 even without a session. The audit meta of a sign-in attempt holds the IP (IPv6 as /64), never the email. operationIds use a `platform_` prefix and every schema starts with `Platform`.
- Activity and logs page with `before` + `limit` (`next_before` is opaque: a time for activity, an entry id for logs) instead of `page`.
- Counters: an outermost middleware counts per minute × route template × status class (+ 7 latency buckets, latency sum, 429s) in 16 sharded in-memory maps; DAU ids collect in memory from `AuthUser`. Every 60 s one Redis pipeline writes `HINCRBY tr:api:{yyyymmddHHMM}`, `PFADD tr:dau:{yyyymmdd}` (minute keys live 48 h, day keys 72 h); on Redis failure the counts wait in memory (bounded).
- The beacon is one Lua call (60/min per IP rate limit, `HINCRBY tr:pv:{yyyymmddHH}`, `PFADD tr:uv:{yyyymmdd}` and hourly `tr:uvh:{hour}`); it always returns 204 but keeps the CSRF origin check (403 without `Origin`). Visitor id = 128-bit hex of HMAC(`derive_key(TOKEN_ENCRYPTION_KEY, "dealpakki/visitor/"+date)`, ip|ua).
- `traffic_rollup` runs every 15 min (not hourly): API minutes at least 5 min old go into `traffic_hourly` (upsert-add), finished page hours into `page` rows and an extra `visitors` kind, today's and yesterday's uniques into `traffic_daily`; `tr:done:*` markers make reruns idempotent. Reads merge Postgres rollups with Redis buckets not yet rolled up (`live: false` when Redis cannot be read). `retention` runs daily. Every job run is recorded in `job_runs` (lock-skipped runs are not).
- Owner responses are cached in Redis (`tr:cache:*`, 60 s; logs 10 s) and carry an `x-cache: hit|miss` header.
- **C9 hardening:** the beacon accepts only the app's known route patterns (an allowlist kept in sync with `apps/web/src/app` by a test, incl. the legal pages) and at most 100 distinct pages per hour; owner sign-in keeps 5 / 15 min per IP, and the overall budget counts only failures (50 / hour), so successful sign-ins never lock the owner out.
- The log layer captures WARN/ERROR into a 10k channel with `try_send`, redacts sensitive field names, takes request id/route/method from the span and batch-inserts every 2 s; the writer's own events are not captured (no recursion).
- Dev note: with `TRUST_PROXY=false` behind the Next dev proxy, every client is `127.0.0.1`, so per-IP sign-in limits are shared locally. In production Caddy forwards to the API with `TRUST_PROXY=true`.

**As built (C11): people and admin management**
- New console tabs: **People** (`/owner/people`, `/owner/people/[id]`) and **Admins** (`/owner/admins`).
- `GET /platform/people?q&role&status&verified&sort=newest|rating|reports|active&page` (brands + creators, never admins; `GET /platform/users` stays the signups report). `GET /platform/users/{id}` returns a person's account, profiles, Instagram, passes, rating + recent reviews, deals by status, orders summary, reports by/against, owner messages and allowed actions; `GET /platform/users/{id}/deals` (no message text); `GET /platform/users/{id}/activity?before&limit` is one time-ordered feed (deals, reviews, orders, reports, audit actions, owner messages) with an opaque `<rfc3339>|<sort_key>` cursor.
- Owner actions reuse the moderation and account-deletion code with `Actor::Owner`: suspend / unsuspend, brand verify / unverify, `DELETE /platform/users/{id} {reason}` (same anonymization as `DELETE /me`; open deals → 409 `active_deals` with the count; admins 404). Audit rows have actor null + `meta.by = "owner"`, shown as "Owner" (`AuditEntry.by_owner`). New audit actions: `user.message`, `admin.create`, `admin.delete`, `admin.reset_password`.
- **Owner messages**: table `owner_messages(user_id, kind info|warning|final_warning, subject 3–120, body 10–5000, sent_to_email, delivered, error)`. `POST /platform/users/{id}/messages` saves the row first, adds a `platform_message` notification (`params.message_kind`), then emails it in an English + Roman Urdu frame when the user has a verified email (else `error = "no verified email"`). `GET /platform/users/{id}/messages` lists them. Account deletion clears `sent_to_email`.
- **Admins**: `GET /platform/admins`, `POST /platform/admins {email, password}` (409 `already_admin` or `email_taken`), `DELETE /platform/admins/{id}` (sets `sessions_valid_after`, anonymizes, revokes sessions), `POST /platform/admins/{id}/password`.
- Rate limits (owner bucket, fail closed): admin writes 30/h, person actions 60/h, messages 30/h. Responses are not cached, so actions show at once.
- Redis: the connection manager reconnects by itself after its connections drop (first request 503 because sessions fail closed, then OK); `tests/redis_recovery.rs` proves it.

## 18. Out of scope for v1 (later)

- Escrow (holding deal money; needs SBP licensing advice)
- Native mobile apps
- Urdu-script (Nastaliq) UI
- TikTok/YouTube stats
- Real-time websockets (polling is fine for v1)
- Automated payouts
