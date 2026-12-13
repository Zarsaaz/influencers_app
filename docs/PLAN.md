# CollabSeal: Micro-Influencer Brand Deals Platform (Plan)

> Naam: **CollabSeal**. Badalna ho to `apps/web/src/lib/site.ts` mein ek jagah badlein.

## Masla

- **Creators** (2k–50k followers, achhi engagement): brands tak rasta nahi. Deal mile bhi to aksar sirf barter milta hai, ya payment late hoti hai ya hoti hi nahi.
- **Brands** (clothing, skincare, cafes, startups): bare influencers mehnge hain. Sahi creator dhoondne mein ghante lagte hain, DMs ka jawab nahi aata, aur fake followers ka pata nahi chalta.
- Dono taraf bharosa aur system ki kami hai.

## Product flow

1. **Creator:**
   - Instagram (Professional/Creator account) se login karta hai, stats khud fetch hote hain.
   - Real-ness score banta hai.
   - Niche, shehar, rate card aur "sirf paid" mode set karta hai.
2. **Brand:**
   - Email signup karta hai (verification email; dev mein Mailpit).
   - Filters ya swipe se creators dhoondta hai.
   - Har offer bhejne par 1 Spark lagta hai.
3. **Deal:**
   - Offer mein raqam ya barter, deliverables, deadline aur payment ki tareekh saaf likhi hoti hai.
   - Accept par chat khulti hai.
   - Creator post ka link deta hai, jo Instagram API se verify hota hai.
   - Brand payment ka saboot deta hai, creator confirm karta hai, dono rating dete hain.
4. **Trust:**
   - Har brand ka public "Pays on time" score.
   - 72 ghante mein jawab na aaye to Spark wapas.
   - Bar bar late karne wala brand flag hota hai.

## Paisa: Sparks (prepaid credits)

| Kis ke liye | Cheez | Qeemat (≈ 1 USD = 280 PKR) |
|---|---|---|
| Brand | 5 Sparks | PKR 499 |
| Brand | 15 Sparks | PKR 1,199 |
| Brand | Brand Pass (30 din): 10 Sparks + advanced filters + campaigns | PKR 1,299 |
| Creator | Free: unlimited offers, 5 applications/mahina | 0 |
| Creator | Creator Pass (30 din): 30 applications, boost, analytics | PKR 299 |

**Credits kyun:**
- JazzCash/Easypaisa par auto-renew aam nahi hota. Prepaid, mobile load jaisa lagta hai.
- Gateway fee chhoti chhoti payments ko mehnga bana deti hai, packs is se bachate hain.

**Escrow:** Launch par platform deal ka paisa nahi rakhega, kyun ke is mein SBP licensing ka masla ho sakta hai. Is par legal advice zaroor lein.

## Tech

- **Monorepo:**
  - `apps/web`: Next.js 16, TypeScript, Tailwind v4, Motion
  - `apps/api`: Rust, Axum 0.8, sqlx 0.9, Redis
  - `infra/`: Docker Compose (Postgres, Redis, Mailpit)
- **API rabta:** Browser sirf same-origin `/api/*` call karta hai. Next.js usay Rust API par forward karta hai.
- **Mock providers:** Instagram aur payments ke liye `Mock` providers development aur tests mein chalte hain. Asli keys sirf local `.env` ya production secret manager mein.

## Phases

Pehle ka kaam (cloud session):

| # | Phase | Status |
|---|---|---|
| 0 | Foundation: monorepo, compose, CI, `/local-up`, cloud script | ✅ |
| 1 | Design system + landing page (solid UI, EN + Roman Urdu) | ✅ |

**v1 product** (poora contract `docs/SPEC.md` mein hai). Waitlist hat kar asal product aa raha hai:

| # | Sub-phase | Kya banega | Status |
|---|---|---|---|
| C0 | SPEC | `docs/SPEC.md`: API, data model, deal flow, Real-ness, payments | ✅ |
| C1 | Foundation + brand auth | Saari tables, sessions, brand signup/signin/verify/reset, app shell | ✅ |
| C2 | Creators + Instagram | Mock Instagram login, onboarding, Real-ness score, media kit `/c/[username]` | ✅ |
| C3 | Brand profile + discovery | Brand profile, creators ki search + swipe, Brand Pass upsell | ✅ |
| C4 | Sparks + billing | Wallet + ledger, mock checkout, JazzCash (config ke peeche), passes | ✅ |
| C5 | Offers, deals, chat | Offer (1 Spark), accept/decline, 72 ghante expiry + refund, chat, notifications | ✅ |
| C6 | Delivery + trust | Post submit/verify, revision, payment, pays-on-time, reviews | ✅ |
| C7 | Campaigns | Campaigns, applications (monthly quota), offer mein convert | ✅ |
| C8 | Reports + admin | Reports, admin panel, suspend, audit log | ✅ |
| C9 | Production hardening | Dockerfiles, CSP, e2e tests, prod compose + Caddy, `docs/DEPLOY.md` | ✅ |
| C10 | Platform owner console | Sirf owner ka dashboard (email aur password hash env mein): users, kamai (money flow), traffic, activity, logs, system. Traffic ka hisaab halka, taake server na baithe. C9 se pehle banega taake C9 ki security review aur e2e ise bhi cover karein | ✅ |

## Bahar ke kaam (owner ki taraf se)

- Meta Developer app aur Business Verification. Is ke baghair sirf test users Instagram se login kar sakte hain.
- Payment aggregator ya JazzCash/Easypaisa merchant accounts. Is ke liye registered business aur bank account chahiye.
- Domain, hosting (VPS) aur SMTP provider (asli emails ke liye).
- Sparks ki qeematein confirm karein (`docs/SPEC.md` §6).
