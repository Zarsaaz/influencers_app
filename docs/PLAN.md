# DealPakki: Micro-Influencer Brand Deals Platform (Plan)

> "DealPakki" ek **working name** hai. Isay badalna ho to `apps/web/src/lib/site.ts` mein ek jagah badlein.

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
  - `backend/`: Rust, Axum 0.8, sqlx 0.9, Redis
  - `infra/`: Docker Compose (Postgres, Redis, Mailpit)
- **API rabta:** Browser sirf same-origin `/api/*` call karta hai. Next.js usay Rust API par forward karta hai.
- **Mock providers:** Instagram aur payments ke liye `Mock` providers development aur tests mein chalte hain. Asli keys sirf local `.env` ya production secret manager mein.

## Phases

| # | Phase | Status |
|---|---|---|
| 0 | Foundation: monorepo, compose, CI, `/local-up`, cloud script | ✅ |
| 1 | Design system + landing page (UI approval) | ✅ review ke liye tayyar |
| 2 | Auth: brand email signup + Instagram login | ⏳ |
| 3 | Profiles, IG sync, Real-ness score, discovery/swipe | ⏳ |
| 4 | Deals + Sparks ledger + chat | ⏳ |
| 5 | Payments: JazzCash, Easypaisa, card (aggregator) | ⏳ |
| 6 | Trust: ratings, reports, admin | ⏳ |
| 7 | Hardening: security review, tests, deploy | ⏳ |

## Bahar ke kaam (owner ki taraf se)

- Meta Developer app aur Business Verification. Is ke baghair sirf test users Instagram se login kar sakte hain.
- Payment aggregator ya JazzCash/Easypaisa merchant accounts. Is ke liye registered business aur bank account chahiye.
- Platform ka final naam aur domain.
