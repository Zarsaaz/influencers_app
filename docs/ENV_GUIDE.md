# Production env variables: step-by-step guide (Roman Urdu)

Yeh guide batati hai ke production server ki `.env.production` file mein har value **kahan se aur kaise** milegi. Deploy ke commands `docs/DEPLOY.md` mein hain; yeh file sirf values ke baare mein hai.

> **Sab se zaroori rule:** passwords, keys, secrets aur tokens kabhi chat, WhatsApp, email ya GitHub par na bhejein. Inhein seedha server par `.env.production` mein likhein (`chmod 600 .env.production`). Claude ko sirf yeh batayein ke kaunsa step ho gaya, ya ghair-secret cheezein (jaise domain ka naam).

## 0. Pehle yeh cheezein tayyar karein

| Cheez | Kis liye | Kitna waqt |
|---|---|---|
| VPS server (2 vCPU, 4 GB RAM, 40 GB, Ubuntu 24.04) | App chalane ke liye | 30 minute |
| Domain (maslan `dealpakki.pk` ya `.com`) | Website ka pata + HTTPS | 1 ghanta, DNS 24 ghante tak |
| Email bhejne wali service (Brevo free plan kaafi hai) | Verify/reset emails | 1 din (domain verify) |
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
3. **Sender banayein:** *Senders → Add a sender* → naam `DealPakki`, email `no-reply@yourdomain.pk`.
4. **SMTP key:** *SMTP & API → SMTP* tab → *Generate a new SMTP key*. Key sirf ek dafa dikhti hai, foran copy karein.
5. `.env.production` mein:
   ```
   SMTP_HOST=smtp-relay.brevo.com
   SMTP_PORT=587
   SMTP_TLS=starttls
   SMTP_USERNAME=<SMTP tab par "Login" wala email/ID>
   SMTP_PASSWORD=<step 4 wali SMTP key>
   EMAIL_FROM="DealPakki <no-reply@yourdomain.pk>"
   ```
   `EMAIL_FROM` ko double quotes mein hi rakhein.

## 5. Instagram login (Meta Developer app)

> Meta ka dashboard waqtan fawaqtan badalta rehta hai; agar kisi button ka naam thora mukhtalif ho to us ke qareeb wala option dhoondein.

1. https://developers.facebook.com par apne Facebook account se login karein aur developer account banayein (phone verify hoga).
2. **My Apps → Create app**. Use case mein Instagram wala option chunein ("Manage messaging & content on Instagram" / "Instagram API with Instagram Login"). App type **Business**. Naam: `DealPakki`.
3. App dashboard mein **Instagram → API setup with Instagram login** kholein. Wahan **Instagram app ID** aur **Instagram app secret** milenge:
   - `INSTAGRAM_APP_ID=<Instagram app ID>`
   - `INSTAGRAM_APP_SECRET=<Instagram app secret>` (yeh secret hai)
4. Isi page par **Set up Instagram business login → Business login settings** mein:
   - **OAuth redirect URIs:** `https://yourdomain.pk/api/v1/auth/instagram/callback`
   - **Deauthorize callback URL** aur **Data deletion request URL**: abhi **khali** chhor dein. Yeh Meta ke signed POST callbacks hain jo DealPakki abhi nahi leta; un ki jagah neeche "Data deletion instructions URL" dein.
5. **App settings → Basic** mein:
   - Privacy Policy URL: `https://yourdomain.pk/privacy`
   - Terms of Service URL: `https://yourdomain.pk/terms`
   - **User data deletion → Data deletion instructions URL:** `https://yourdomain.pk/data-deletion`
   - App icon (DealPakki logo) aur category.
6. **Testing (App Review se pehle):** *App roles → Roles → Instagram testers* mein apne aur kuch creators ke Instagram accounts add karein. Woh apni Instagram app mein *Settings → Apps and websites → Tester invites* se invite accept karein. App Review se pehle sirf yahi log login kar sakte hain.
7. **Business Verification:** *Business settings → Security Center* mein apni business ke documents de kar verify karein.
8. **App Review:** *App Review → Permissions and features* mein `instagram_business_basic` ke liye **Advanced access** request karein. Ek chhoti screen recording chahiye jo dikhaye: creator "Continue with Instagram" dabata hai → Instagram par allow karta hai → DealPakki par us ke stats dikhte hain. Privacy policy aur data deletion pages live hone chahiye.
9. Baqi values:
   ```
   INSTAGRAM_PROVIDER=live
   INSTAGRAM_REDIRECT_URI=        (khali chhor dein, khud https://DOMAIN/... ban jayega)
   INSTAGRAM_GRAPH_VERSION=v23.0  (Meta naya version de to update karein)
   ```

**App Review approve hone tak:** `INSTAGRAM_PROVIDER=live` hi rakhein; sirf testers login kar sakenge. `mock` production mein kabhi na lagayein (is se koi bhi kisi bhi creator ke naam se login kar sakta hai).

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
docker run --rm dealpakki-api:latest platform-admin-hash --email you@gmail.com --password 'kam-az-kam-14-characters-wala-password'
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
- [ ] Brevo mein domain "Authenticated" ho gaya
- [ ] Meta app ban gayi, redirect URI add ho gaya, testers add ho gaye (App Review ki halat)
- [ ] JazzCash: sandbox mila / live mila / abhi nahi (to `PAYMENT_PROVIDER=off`)
- [ ] `.env.production` server par bhar di (`chmod 600`)
- [ ] Sparks ki qeematein confirm (SPEC §6: 5 Sparks Rs 499, 15 Sparks Rs 1,199, Brand Pass Rs 1,299, Creator Pass Rs 299), ya nayi qeematein
