# Production env variables: step-by-step guide (Roman Urdu)

Yeh guide batati hai ke production server ki `.env.production` file mein har value **kahan se aur kaise** milegi. Deploy ke commands `docs/DEPLOY.md` mein hain; yeh file sirf values ke baare mein hai.

> **Sab se zaroori rule:** passwords, keys, secrets aur tokens kabhi chat, WhatsApp, email ya GitHub par na bhejein. Inhein seedha server par `.env.production` mein likhein (`chmod 600 .env.production`). Claude ko sirf yeh batayein ke kaunsa step ho gaya, ya ghair-secret cheezein (jaise domain ka naam).

## 0. Pehle yeh cheezein tayyar karein

| Cheez | Kis liye | Kitna waqt |
|---|---|---|
| VPS server (2 vCPU, 4 GB RAM, 40 GB, Ubuntu 24.04) | App chalane ke liye | 30 minute |
| Domain (maslan `collabseal.com` ya `.com`) | Website ka pata + HTTPS | 1 ghanta, DNS 24 ghante tak |
| Email bhejne wali service (Brevo ya Resend, dono ka free plan kaafi hai) | Verify/reset emails | 1 din (domain verify) |
| Meta Developer account + app | Creators ka Instagram login | Setup 1 ghanta, App Review 1–4 hafte |
| JazzCash merchant account | Sparks ki payments | 1–4 hafte (business documents) |
| Apni Gmail + password manager | Owner console login | 10 minute |

Jab tak Meta App Review ya JazzCash approve na ho, site phir bhi live ho sakti hai (section 5 aur 6 dekhein).

## 1. Server aur domain

### `DOMAIN`
1. Domain khareedein (Namecheap, Cloudflare, ya PKNIC `.pk` ke liye).
2. VPS ka public IP note karein (VPS dashboard par likha hota hai).
3. Domain ki DNS settings mein **A record** banayein: Name `@`, Value = VPS ka IP. Chahein to `www` ka bhi A record banayein.
4. 5–30 minute baad check karein: `ping yourdomain.pk` wahi IP dikhaye.
5. `.env.production` mein: `DOMAIN=yourdomain.pk` (https:// ke baghair).

### `ACME_EMAIL`
Aap ka koi bhi email jahan HTTPS certificate ke notices aayein (maslan aap ki Gmail). Yeh secret nahi hai.

## 2. Database aur Redis ke passwords

### `POSTGRES_PASSWORD` aur `REDIS_PASSWORD`
Server par yeh command do dafa chalayein, har dafa naya output aayega:

```bash
openssl rand -hex 32
```

Pehla output `POSTGRES_PASSWORD=` ke aage, doosra `REDIS_PASSWORD=` ke aage. Inhein yaad rakhne ki zaroorat nahi; file mein mehfooz rahenge.

> `POSTGRES_PASSWORD` sirf pehli dafa database bante waqt lagta hai. Baad mein badalna ho to `docs/DEPLOY.md` dekhein.

## 3. Encryption key

### `TOKEN_ENCRYPTION_KEY`
```bash
openssl rand -base64 32
```
Output ko `TOKEN_ENCRYPTION_KEY=` ke aage likhein. **Yeh key ek dafa bana kar kabhi na badlein**: badalne se creators ke Instagram tokens parhe nahi jayenge aur sab ko dobara login karna padega. Is key ka backup apne password manager mein rakhein.

## 4. Email (SMTP), Brevo ke saath

Kisi bhi SMTP service se kaam chalega (Brevo, Mailgun, Postmark, Amazon SES). Neeche Brevo ke steps hain kyunke us ka free plan rozana ~300 emails deta hai.

1. **Account:** https://www.brevo.com par signup karein.
2. **Domain verify karein:** Brevo mein *Senders, Domains & Dedicated IPs → Domains → Add a domain* → apna domain likhein. Brevo kuch **DNS records** dega (TXT: Brevo code, DKIM, aur DMARC). Yeh records apne domain ki DNS settings mein bilkul waise hi add karein, phir Brevo mein *Authenticate* dabayein. Isi se emails spam mein nahi jayengi.
3. **Sender banayein:** *Senders → Add a sender* → naam `CollabSeal`, email `no-reply@yourdomain.pk`.
4. **SMTP key:** *SMTP & API → SMTP* tab → *Generate a new SMTP key*. Key sirf ek dafa dikhti hai, foran copy karein.
5. `.env.production` mein:
   ```
   SMTP_HOST=smtp-relay.brevo.com
   SMTP_PORT=587
   SMTP_TLS=starttls
   SMTP_USERNAME=<SMTP tab par "Login" wala email/ID>
   SMTP_PASSWORD=<step 4 wali SMTP key>
   EMAIL_FROM="CollabSeal <no-reply@yourdomain.pk>"
   ```
   `EMAIL_FROM` ko double quotes mein hi rakhein.

## 4b. Email (SMTP), Resend ke saath (Brevo ki jagah)

Resend ka free plan: **100 emails rozana** (UTC raat 12 baje reset), **3,000 mahana**, 3 domains tak. CollabSeal ki verify/reset/deal emails ke liye shuru mein kaafi hai. Brevo aur Resend mein se **ek** chunein, dono nahi.

1. **Account:** https://resend.com par signup karein (credit card nahi chahiye).
2. **Domain add karein:** *Domains → Add Domain* → `collabseal.com` likhein, region koi bhi (maslan Tokyo ya Ireland, jo Pakistan ke qareeb ho).
3. **DNS records:** Resend 3 records dikhayega. Yeh apne domain ki DNS settings (Namecheap, GoDaddy, Cloudflare...) mein bilkul waise hi copy-paste karein:
   | Type | Name (host) | Value |
   |---|---|---|
   | `TXT` (DKIM) | `resend._domainkey` | Resend wali lambi `p=MIGf...` value |
   | `MX` (bounce) | `send` | `feedback-smtp.<region>.amazonses.com`, priority `10` |
   | `TXT` (SPF) | `send` | `v=spf1 include:amazonses.com ~all` |

   Name mein sirf `send` ya `resend._domainkey` likhein, poora `send.collabseal.com` nahi (zyada tar DNS panel domain khud jor dete hain). Yeh records `send.` subdomain par hain, is liye aap ki apni inbox wali MX (Gmail/Zoho) se takraate nahi. Cloudflare par CNAME ho to orange cloud (proxy) **off** rakhein.
4. **Optional magar behtar (DMARC):** ek aur `TXT` record, name `_dmarc`, value `v=DMARC1; p=none;`. Gmail/Yahoo is se emails par zyada bharosa karte hain.
5. Resend mein *Verify DNS Records* dabayein. Aam taur par chand minute, kabhi 24 ghante tak lagte hain. Status **Verified** hona chahiye.
6. **API key:** *API Keys → Create API Key* → naam `collabseal-prod`, permission **Sending access**, domain `collabseal.com`. Key `re_...` sirf ek dafa dikhti hai, foran copy karein. Yahi SMTP password hai.
7. `.env.production` mein:
   ```
   SMTP_HOST=smtp.resend.com
   SMTP_PORT=465
   SMTP_TLS=tls
   SMTP_USERNAME=resend
   SMTP_PASSWORD=<step 6 wali re_... key>
   EMAIL_FROM="CollabSeal <no-reply@collabseal.com>"
   ```
   Port 465 blocked ho to `SMTP_PORT=587` aur `SMTP_TLS=starttls` bhi chalta hai. `SMTP_USERNAME` hamesha lafz `resend` hi hai.
8. **Test:** deploy ke baad apne Gmail se signup karein; "Confirm your email" aani chahiye. Resend ke *Emails* page par har email ka status dikhta hai (Delivered / Bounced).

Note: Resend sirf **bhejta** hai. `support@collabseal.com` jaisa inbox jahan log jawab dein, woh alag cheez hai (Zoho Mail free, Google Workspace, ya Cloudflare Email Routing se apne Gmail par forward).

## 5. Instagram login (Meta Developer app)

> Yeh steps Meta ki official docs ("Instagram API with Instagram Login", December 2026) se mila kar likhe gaye hain. Meta ka dashboard badalta rehta hai; kisi button ka naam thora mukhtalif ho to us ke qareeb wala option dhoondein.

**Tarteeb zaroori hai:** pehle site domain par live ho (sections 1–4, `PAYMENT_PROVIDER=off` bhi chalega), phir Meta app, phir tester login, aur aakhir mein App Review. App Review maangne se pehle Meta kam az kam **ek kamyab API call** dekhna chahta hai, jo tester ke live site par login karne se ho jati hai.

### 5.1 App banayein (10 minute)
1. https://developers.facebook.com par Facebook account se login karein, developer account register karein (phone/email verify).
2. https://developers.facebook.com/apps/creation/ kholein (ya **My Apps → Create App**).
3. **App details:** naam `CollabSeal`, contact email (aap ka support email). **Next**.
4. **Use case:** **Other** chunein. **Next**.
5. **App type:** **Business** chunein (Instagram product sirf Business type app mein lagta hai).
6. **Business portfolio:** agar aap ka business portfolio (business.facebook.com) hai to use chunein; warna "I don't want to connect a business portfolio yet". Business Verification baad mein **App settings → Basic** se ho sakti hai, lekin app publish (Live) karne se pehle zaroori hai.
7. App ban jaye to dashboard mein **Add product → Instagram → Set up**. Is se **API setup with Instagram login** ka panel aata hai (Facebook login wala option nahi chunna).

### 5.2 App ID aur secret (5 minute)
1. **Instagram → API setup with Instagram login** kholein.
2. Section **3. Set up Instagram business login → Business login settings** mein:
   - **Instagram App ID** → `INSTAGRAM_APP_ID=` (yeh Facebook App ID se alag number hai; Instagram wala hi lena hai)
   - **Instagram app secret** → `INSTAGRAM_APP_SECRET=` (**secret**: sirf server ki `.env.production` mein)
3. Isi **Business login settings** mein:
   - **OAuth redirect URIs:** bilkul yeh likhein: `https://yourdomain.pk/api/v1/auth/instagram/callback` (exact match chahiye; aakhir mein `/` mat lagayein, aur agar Meta khud laga de to hata dein). **Save**.
   - **Deauthorize callback URL** aur **Data deletion request URL:** khali chhor dein (yeh signed POST callbacks hain jo CollabSeal abhi nahi leta).
4. `.env.production` mein `INSTAGRAM_PROVIDER=live`, `INSTAGRAM_REDIRECT_URI=` (khali), `INSTAGRAM_GRAPH_VERSION=v23.0`. Phir `docker compose ... up -d` se API restart karein.

### 5.3 Testers (App Review se pehle) (15 minute)
1. Login sirf **Instagram professional accounts** (Business ya Creator) se hota hai, aur tester account **public** hona chahiye. Apne Instagram mein: *Settings → Account type and tools → Switch to professional account* (free).
2. Dashboard mein **App Roles → Roles** (ya **Instagram → API setup with Instagram login**) mein tester ke taur par apna Instagram account add karein. Zyada testers bhi add ho sakte hain.
3. Agar Instagram par invite aaye to accept karein (Instagram app: *Settings → Website permissions / Apps and websites → Tester invites*; yeh step har account par nahi aata).
4. Ab live site par `https://yourdomain.pk/signup?role=creator` → **Continue with Instagram** → allow. Creator dashboard par aap ke stats aa jayein to **pehli kamyab API call** ho gayi.

### 5.4 App Review (1–4 hafte)
Aam creators (jo app mein tester nahi) ke login ke liye `instagram_business_basic` ka **Advanced Access** chahiye, jo App Review se milta hai.
1. **App settings → Basic** mukammal karein:
   - **App icon** 1024×1024 (CollabSeal logo)
   - **Privacy Policy URL:** `https://yourdomain.pk/privacy`
   - **Terms of Service URL:** `https://yourdomain.pk/terms`
   - **User data deletion:** "Data deletion instructions URL" chunein aur `https://yourdomain.pk/data-deletion` dein
   - **Category** aur **Business email** (aap ka support email)
2. **Business Verification:** business portfolio connect kar ke (**App settings → Basic** ya business.facebook.com → *Security Center*) documents se verify karein. Pakistan mein aam tor par NTN / business registration aur business ka address/phone kaam aata hai.
3. Review shuru: **Instagram → API setup with Instagram login → Complete app review → Continue to app review → App Review → Requests → Edit**.
4. `instagram_business_basic` ke liye **Advanced Access** request karein aur yeh dein:
   - **Use ki wazahat** (English), maslan: *"Creators sign in with their Instagram professional account so brands can see their verified follower count, engagement and recent posts on CollabSeal. We only read the creator's own profile and media; we never post or message."*
   - **Screencast** (1–2 minute): CollabSeal ka creator signup → "Continue with Instagram" button saaf dikhe → Instagram par allow → CollabSeal par stats aur recent posts dikhein. Login button screencast aur app dono mein nazar aana chahiye.
   - **Reviewer ke liye step-by-step instructions** aur test login: reviewer ko kaun sa URL kholna hai aur kis Instagram test account se login karna hai.
5. Approve hone ke baad app ko **Live** mode mein karein (dashboard ke upar App Mode toggle). Ab koi bhi professional Instagram account login kar sakega.

### Meta se pehle aur review ke dauraan
- Production mein `INSTAGRAM_PROVIDER=live` hi rakhein; review tak sirf testers login karenge. `mock` production mein kabhi nahi (koi bhi kisi bhi creator ke naam se login kar sakta hai).
- Instagram tokens 60 din chalte hain; CollabSeal khud unhein refresh karta hai (background job), aap ko kuch nahi karna.

## 6. Payments (JazzCash)

### Agar JazzCash abhi approve nahi hua
`PAYMENT_PROVIDER=off` rakhein. Site chalegi, sirf Sparks/passes ki khareedari band rahegi ("jald aa raha hai" message). Zaroorat ho to admin panel se brands ko Sparks haath se de sakte hain. Is mode mein JazzCash ki koi value nahi chahiye.

### JazzCash merchant account kaise milega
1. https://www.jazzcash.com.pk par **Business / Merchant** section mein online payment gateway (Page Redirection / hosted checkout) ke liye apply karein.
2. Aam tor par yeh documents maange jaate hain: business registration / NTN, owner ka CNIC, business bank account, aur live website jis par privacy, terms aur refund policy ho.
3. Pehle **sandbox** credentials milte hain (Merchant ID, Password, Integrity Salt). Inhein sirf ek non-public test server par `ALLOW_JAZZCASH_SANDBOX=true` ke saath test karein (`docs/DEPLOY.md` section 11), aur baad mein wapas `false` kar dein.
4. JazzCash ko yeh **Return URL** dein: `https://yourdomain.pk/api/v1/payments/jazzcash/return`
5. Approval ke baad **live merchant portal** se live credentials milenge:
   ```
   PAYMENT_PROVIDER=live
   JAZZCASH_MERCHANT_ID=<live merchant ID>
   JAZZCASH_PASSWORD=<live password>          (secret)
   JAZZCASH_INTEGRITY_SALT=<live integrity salt>  (secret)
   JAZZCASH_ENDPOINT=<JazzCash ka diya hua live Page Redirection URL, payments.jazzcash.com.pk wala>
   JAZZCASH_INQUIRY_ENDPOINT=                 (khali; zaroorat ho to JazzCash ka diya hua Status Inquiry URL)
   ALLOW_JAZZCASH_SANDBOX=false
   ```
6. Pehli live payment chhoti raqam se khud test karein. Payment confirm hone ka tareeqa (Status Inquiry) abhi sandbox par verify hona baqi hai; pehle test ke baad Claude ko batayein ke kya hua.

Easypaisa aur card abhi "jald aa raha hai" dikhate hain; un ke liye merchant docs ya kisi aggregator ka account chahiye.

## 6b. Support email (`NEXT_PUBLIC_SUPPORT_EMAIL`)

Privacy, terms aur data deletion pages par yahi email dikhta hai, aur Meta App Review bhi isi par likh sakta hai. Ek aisa mailbox banayein jo aap waqai parhte hon (maslan `support@yourdomain.pk`, Brevo ya domain ke email se), aur `.env.production` mein `NEXT_PUBLIC_SUPPORT_EMAIL=support@yourdomain.pk` likhein. Yeh web image build hote waqt lagta hai, is liye badalne ke baad `docker compose ... up -d --build` chalayein.

## 7. Owner console (sirf aap)

`PLATFORM_ADMIN_EMAIL_HASH` aur `PLATFORM_ADMIN_PASSWORD_HASH` server par images build hone ke baad banayein:

```bash
docker run --rm collabseal-api:latest platform-admin-hash --email you@gmail.com --password 'kam-az-kam-14-characters-wala-password'
```

1. Password kam az kam 14 characters ka ho, password manager se banayein aur wahin save karein.
2. Command do lines dega. Dono `.env.production` mein paste karein. Password wali line **single quotes** ke saath hi rehni chahiye (us mein `$` hota hai).
3. Login: `https://yourdomain.pk/owner/signin`. Is page ka link site par kahin nahi hai; bookmark kar lein.

> Shell history mein password reh jata hai. Command chalane ke baad `history -c` chala dein, ya command se pehle ek space laga dein.

## 8. Moderation admin (`/admin`)

Yeh env mein nahi hota. Stack chalne ke baad ek dafa:
```bash
docker compose --env-file .env.production -f infra/docker-compose.prod.yml run --rm --no-deps api create-admin --email admin@yourdomain.pk --password 'lamba-password'
```

## 9. Jo values waise hi rehni hain

`RUST_LOG`, `DATABASE_MAX_CONNECTIONS=10`, `ARGON2_MAX_CONCURRENCY=3`, `ALLOW_MOCK_PROVIDERS=false`. Baqi (`APP_ENV`, `DATABASE_URL`, `REDIS_URL`, `TRUST_PROXY`…) compose file khud set karti hai.

## 10. Check list (Claude ko kya batana hai)

Jab ho jaye, Claude ko sirf yeh batayein (koi secret nahi):
- [ ] Domain ka naam, aur DNS VPS par point ho gaya
- [ ] Brevo mein domain "Authenticated" ho gaya (ya Resend mein "Verified")
- [ ] Meta app ban gayi, redirect URI add ho gaya, testers add ho gaye (App Review ki halat)
- [ ] JazzCash: sandbox mila / live mila / abhi nahi (to `PAYMENT_PROVIDER=off`)
- [ ] `.env.production` server par bhar di (`chmod 600`)
- [ ] Sparks ki qeematein confirm (SPEC §6: 5 Sparks Rs 499, 15 Sparks Rs 1,199, Brand Pass Rs 1,299, Creator Pass Rs 299), ya nayi qeematein
