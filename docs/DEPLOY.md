# Deploying CollabSeal to a server

This guide takes you from an empty VPS to `https://your-domain` running CollabSeal, and covers the day-to-day jobs after that: backups, upgrades, logs and rollbacks. Copy each command as it is. Lines starting with `#` are explanations, not commands.

## Khulasa (Roman Urdu)

- **Kya chahiye:** ek VPS (2 vCPU, 4 GB RAM, 40 GB SSD, Ubuntu 24.04), apna domain, ek SMTP email provider (Brevo, Mailgun, Postmark ya Amazon SES), Meta (Instagram) app aur JazzCash merchant credentials.
- **Kaise chalta hai:** sab kuch Docker mein chalta hai. Caddy khud HTTPS certificate leta hai. Bahar se sirf ports 80 aur 443 khulay hain; database aur Redis andar band hain.
- **Pehli dafa:** domain ka A record server ke IP par lagao → Docker install karo → code clone karo → `.env.production` bharo (secrets `openssl rand` se banao) → `dp build` → `dp up -d` → `create-admin` se pehla admin banao.
- **Roz ka kaam:** backup har raat 3 bajay (PKT) khud hota hai, 14 din tak rakhta hai. Hafte mein ek dafa backup apne laptop par copy kar lo.
- **Update:** `git pull` → backup → `dp build` → `dp up -d`. Migrations khud chalti hain.
- **Payments:** production mein sirf JazzCash ke **live** credentials aur live `JAZZCASH_ENDPOINT` lagao. Sandbox credentials public server par kabhi nahi.
- **Masla ho to:** `dp ps` aur `dp logs api` dekho, ya owner console (`/owner`) ka Logs page.

## Contents

1. [How it fits together](#1-how-it-fits-together)
2. [What you need](#2-what-you-need)
3. [DNS](#3-dns)
4. [Prepare the server](#4-prepare-the-server)
5. [Install Docker](#5-install-docker)
6. [Get the code](#6-get-the-code)
7. [Create `.env.production`](#7-create-envproduction)
8. [First deploy](#8-first-deploy)
9. [Create the first admin](#9-create-the-first-admin)
10. [Email (SMTP, SPF, DKIM)](#10-email-smtp-spf-dkim)
11. [Instagram and JazzCash: from test to live](#11-instagram-and-jazzcash-from-test-to-live)
12. [Health checks and logs](#12-health-checks-and-logs)
13. [Backups and restore](#13-backups-and-restore)
14. [Upgrades and migrations](#14-upgrades-and-migrations)
15. [Rollback](#15-rollback)
16. [Security checklist](#16-security-checklist)
17. [Troubleshooting](#17-troubleshooting)
18. [Environment variable reference](#18-environment-variable-reference)
19. [Deploying with Dokploy (demo server)](#19-deploying-with-dokploy-demo-server)

## 1. How it fits together

```
Internet ──► caddy :80/:443  (HTTPS certificates, HSTS, compression)
               ├─ /api/*  ──► api :8080   (Rust)  ──► postgres, redis
               └─ /*      ──► web :3000   (Next.js) ──► api (server-side calls)

migrate   runs `server migrate` once before the API starts, then exits
backup    pg_dump every night at 03:00 PKT into the `backups` volume (keeps 14)
```

Everything is defined in `infra/docker-compose.prod.yml` and `infra/Caddyfile`:

| Service | Image | Reachable from the internet? |
|---|---|---|
| `caddy` | `caddy:2-alpine` | Yes: ports 80 and 443 (the only ones) |
| `web` | built from `apps/web/Dockerfile` | No, only through Caddy |
| `api` | built from `apps/api/Dockerfile` | No, only through Caddy (`/api/*`) |
| `migrate` | same image as `api` | No; runs once and exits |
| `postgres` | `postgres:17-alpine` | No; internal network without internet access |
| `redis` | `redis:7-alpine` (password protected) | No; internal network without internet access |
| `backup` | `postgres:17-alpine` | No |

Data lives in Docker volumes: `pgdata` (database), `redisdata` (sessions), `caddy_data` (HTTPS certificates), `backups` (database dumps).

## 2. What you need

**A VPS (virtual server):**

| | Minimum | Comfortable |
|---|---|---|
| CPU | 2 vCPU | 4 vCPU |
| RAM | 4 GB (+ 2 GB swap, set up below) | 8 GB |
| Disk | 40 GB SSD | 80 GB SSD |
| OS | Ubuntu 24.04 LTS (64-bit, x86_64 or arm64) | same |

Pick a region close to Pakistan (for example the Middle East, India or Singapore) for lower latency. The images are built on the server itself; the first build compiles the Rust API and takes 10 to 25 minutes on 2 vCPUs. Later builds reuse the cache and are much faster.

**Accounts and details** (you can start with only the first three and add the rest later):

- A domain name, for example `collabseal.com`, and access to its DNS settings.
- An SMTP email provider account (section 10).
- An email address for Let's Encrypt certificate notices.
- A Meta developer app for Instagram login (section 11).
- JazzCash merchant credentials, sandbox first (section 11).

## 3. DNS

At your domain registrar or DNS host, create:

| Type | Name | Value |
|---|---|---|
| `A` | `@` (the bare domain) | your server's IPv4 address |
| `AAAA` | `@` | your server's IPv6 address (only if it has one) |
| `A` | `www` | same IPv4 (optional; see the `www` redirect in `infra/Caddyfile`) |

Check it from your laptop (it can take a few minutes to an hour to spread):

```bash
dig +short collabseal.com     # must print your server's IP
```

Caddy can only get the HTTPS certificate once this points at the server and ports 80 and 443 are open.

## 4. Prepare the server

Log in as root the first time (your provider shows how), then create a normal user with sudo and SSH-key login. Replace `owner` with the name you want.

```bash
adduser owner
usermod -aG sudo owner
# Copy root's authorized SSH key to the new user (if you added a key when creating the VPS):
rsync --archive --chown=owner:owner ~/.ssh /home/owner
```

Log out and log back in as `owner` (`ssh owner@your-server-ip`). From here on, work as this user.

**Updates and automatic security patches:**

```bash
sudo apt update && sudo apt -y upgrade
sudo apt -y install unattended-upgrades git
sudo dpkg-reconfigure -plow unattended-upgrades    # answer "Yes"
```

**Firewall** (SSH, HTTP, HTTPS and HTTP/3 only):

```bash
sudo ufw allow OpenSSH
sudo ufw allow 80/tcp
sudo ufw allow 443/tcp
sudo ufw allow 443/udp
sudo ufw enable
sudo ufw status
```

Note: Docker opens the ports a container publishes even past `ufw`. That is why only `caddy` publishes ports in the compose file. Never add `ports:` to `postgres`, `redis`, `api` or `web`.

**Swap** (gives the Rust build room on a 4 GB server):

```bash
sudo fallocate -l 2G /swapfile
sudo chmod 600 /swapfile
sudo mkswap /swapfile
sudo swapon /swapfile
echo '/swapfile none swap sw 0 0' | sudo tee -a /etc/fstab
```

**SSH hardening** (only after you have confirmed you can log in with your key as `owner`):

```bash
sudo sed -i -E 's/^#?PasswordAuthentication .*/PasswordAuthentication no/; s/^#?PermitRootLogin .*/PermitRootLogin no/' /etc/ssh/sshd_config
sudo systemctl restart ssh
```

## 5. Install Docker

Use Docker's official packages (these commands follow https://docs.docker.com/engine/install/ubuntu/):

```bash
sudo apt -y install ca-certificates curl
sudo install -m 0755 -d /etc/apt/keyrings
sudo curl -fsSL https://download.docker.com/linux/ubuntu/gpg -o /etc/apt/keyrings/docker.asc
sudo chmod a+r /etc/apt/keyrings/docker.asc
echo "deb [arch=$(dpkg --print-architecture) signed-by=/etc/apt/keyrings/docker.asc] https://download.docker.com/linux/ubuntu $(. /etc/os-release && echo "$VERSION_CODENAME") stable" \
  | sudo tee /etc/apt/sources.list.d/docker.list > /dev/null
sudo apt update
sudo apt -y install docker-ce docker-ce-cli containerd.io docker-buildx-plugin docker-compose-plugin

# Let your user run docker without sudo (log out and back in afterwards).
# Members of the docker group are effectively root, so add only yourself.
sudo usermod -aG docker $USER
```

After logging back in, check:

```bash
docker version
docker compose version     # needs v2.24 or newer
```

## 6. Get the code

```bash
sudo mkdir -p /opt/collabseal
sudo chown $USER:$USER /opt/collabseal
git clone https://github.com/Zarsaaz/influencers_app.git /opt/collabseal
cd /opt/collabseal
```

(For a private repository, add a read-only deploy key to GitHub first, or use `gh auth login`.)

**The `dp` shortcut.** Every compose command needs the env file and the compose file. Save typing with an alias:

```bash
echo "alias dp='docker compose --env-file /opt/collabseal/.env.production -f /opt/collabseal/infra/docker-compose.prod.yml'" >> ~/.bashrc
source ~/.bashrc
```

From now on `dp <command>` means `docker compose --env-file .env.production -f infra/docker-compose.prod.yml <command>`, and it works from any folder.

## 7. Create `.env.production`

```bash
cd /opt/collabseal
cp .env.production.example .env.production
chmod 600 .env.production
nano .env.production       # or vim
```

The file explains every variable; the full list is also in [section 18](#18-environment-variable-reference). Generate the secrets with these commands and paste each result:

| Variable | How to fill it |
|---|---|
| `DOMAIN` | your domain without `https://`, e.g. `collabseal.com` |
| `ACME_EMAIL` | your email (Let's Encrypt notices) |
| `POSTGRES_PASSWORD` | `openssl rand -hex 32` |
| `REDIS_PASSWORD` | `openssl rand -hex 32` (a different value) |
| `TOKEN_ENCRYPTION_KEY` | `openssl rand -base64 32` |
| `SMTP_*`, `EMAIL_FROM` | from your email provider (section 10) |
| `INSTAGRAM_*` | from your Meta app (section 11) |
| `JAZZCASH_*` | from the JazzCash merchant portal (section 11) |
| `PLATFORM_ADMIN_*` | generated in step 8.2 below |

Rules that save you a failed start:

- Keep `TOKEN_ENCRYPTION_KEY` forever: it encrypts the stored Instagram tokens. Changing it means every creator has to sign in again.
- Database and Redis passwords: letters and digits only (`-hex` gives exactly that), because they go inside connection URLs.
- Values with spaces or `<>` go in double quotes: `EMAIL_FROM="CollabSeal <no-reply@collabseal.com>"`.
- Values containing `$` go in single quotes: `PLATFORM_ADMIN_PASSWORD_HASH='$argon2id$...'`.
- Keep a copy of the filled-in file in your password manager. If the server is lost, you need it (plus a backup) to rebuild.

The API checks the whole file when it starts and refuses to run, listing every problem at once, if something is unsafe for production: the development `TOKEN_ENCRYPTION_KEY`, the development owner-console login, an `http://` site address, SMTP without TLS to a remote server, mock Instagram/payments without `ALLOW_MOCK_PROVIDERS=true`, or the JazzCash sandbox without `ALLOW_JAZZCASH_SANDBOX=true`.

These checks only run when `APP_ENV=production`. You do not set it yourself: the compose file and the API image both set it. Without it the API would run in development mode (no Secure cookies, development defaults), so if you ever start the API image some other way, `APP_ENV=production` is required.

## 8. First deploy

### 8.1 Build the images

```bash
dp build
```

The first build downloads base images and compiles everything (10 to 25 minutes). If it stops with `required variable ... is missing a value`, fill that variable in `.env.production`.

### 8.2 Owner console login (optional, recommended)

The owner console at `https://your-domain/owner` shows users, money, traffic, activity and logs. It has no database account: its login is a pair of hashes in `.env.production`. Generate them for your own email and a long password (at least 14 characters):

```bash
 docker run --rm collabseal-api:latest platform-admin-hash --email you@gmail.com --password 'a-long-owner-password'
```

(The space at the start keeps the command, with your password, out of the shell history.)

It prints two lines. Paste them into `.env.production`, replacing the empty `PLATFORM_ADMIN_EMAIL_HASH=` and `PLATFORM_ADMIN_PASSWORD_HASH=''` lines, and keep the single quotes around the password hash. Leave both empty to keep the console switched off.

### 8.3 Start everything

```bash
dp up -d
```

What happens, in order: Postgres starts → `migrate` creates the tables and exits → Redis is healthy → the API starts → the website starts → Caddy gets the HTTPS certificate. Watch it:

```bash
dp ps                 # every service "running (healthy)", migrate "exited (0)"
dp logs -f caddy      # look for "certificate obtained successfully", then Ctrl+C
```

Open `https://your-domain`. Sign up as a brand with your own email to check that the verification email arrives.

## 9. Create the first admin

Moderation admins (`/admin`: users, reports, deals, audit log) are created from the command line; there is no public admin signup.

```bash
 dp run --rm --no-deps api create-admin --email admin@your-domain --password 'a-long-admin-password'
```

Running it again for the same email resets that admin's password, verifies the email, reactivates the account and signs out its old sessions. Sign in at `https://your-domain/signin`.

The demo data command (`seed-demo`) is for development only and refuses to run in production.

## 10. Email (SMTP, SPF, DKIM)

CollabSeal sends verify-email, password-reset and deal notification emails through any SMTP provider. Common choices:

| Provider | `SMTP_HOST` | Port / `SMTP_TLS` |
|---|---|---|
| Brevo | `smtp-relay.brevo.com` | 587 / `starttls` |
| Mailgun | `smtp.mailgun.org` (EU: `smtp.eu.mailgun.org`) | 587 / `starttls` |
| Postmark | `smtp.postmarkapp.com` | 587 / `starttls` |
| Amazon SES | `email-smtp.<region>.amazonaws.com` | 587 / `starttls` (or 465 / `tls`) |

Steps:

1. Create the account and **add your domain** in the provider's dashboard.
2. The provider shows DNS records to add. Add all of them at your DNS host:
   - **SPF** (`TXT` on `@`): says which servers may send mail for your domain, e.g. `v=spf1 include:<provider value> ~all`. A domain has only one SPF record; merge includes if you already have one.
   - **DKIM** (`TXT` or `CNAME` records with names like `xxx._domainkey`): signs your emails.
   - **DMARC** (`TXT` on `_dmarc`): start with `v=DMARC1; p=none; rua=mailto:you@your-domain`.
3. Wait until the dashboard shows the domain as verified.
4. Create SMTP credentials and put them in `SMTP_USERNAME` / `SMTP_PASSWORD`. Set `EMAIL_FROM` to an address on the verified domain, e.g. `"CollabSeal <no-reply@collabseal.com>"`.
5. Apply the change: `dp up -d`, then test with a brand signup or "forgot password".

Production refuses `SMTP_TLS=none` (plain text) unless the SMTP server is on the same machine (`localhost`), so passwords and reset links never cross the internet unencrypted. If emails do not arrive, check `dp logs api | grep -i smtp` and the provider's activity log, and look in the spam folder.

## 11. Instagram and JazzCash: from test to live

After any change to `.env.production`, apply it with `dp up -d` (this recreates the API container with the new values; `dp restart` does **not** re-read the file).

### Instagram (creator sign-in)

1. At https://developers.facebook.com create an app (type **Business**) and add the **Instagram** product, using **"API setup with Instagram login"**.
2. Add the redirect URI exactly: `https://your-domain/api/v1/auth/instagram/callback`.
3. Request the `instagram_business_basic` permission.
4. Fill in the app settings Meta asks for: privacy policy URL `https://your-domain/privacy`, terms `https://your-domain/terms`, an app icon and data-deletion instructions.
5. Put the Instagram app ID and secret in `INSTAGRAM_APP_ID` / `INSTAGRAM_APP_SECRET`, keep `INSTAGRAM_PROVIDER=live`, and run `dp up -d`.
6. **Before App Review**, the app is in development mode: only Instagram accounts you add under *App roles → Roles* (as testers, who must accept the invite) can sign in. Use this to test the full creator flow with your own accounts.
7. Submit **Business Verification** and **App Review** (a short screen recording of the sign-in flow). Once approved, switch the app to **Live**; any creator with a Professional (Business or Creator) account can then sign in.

### JazzCash (payments)

Production expects **live** JazzCash: the live merchant credentials and `JAZZCASH_ENDPOINT` set to the live form URL (host `payments.jazzcash.com.pk`, usually `https://payments.jazzcash.com.pk/CustomerPortal/transactionmanagement/merchantform/`). An empty `JAZZCASH_ENDPOINT` means the sandbox, and production refuses to start with the sandbox unless `ALLOW_JAZZCASH_SANDBOX=true`. Sandbox payments use test wallets, so with sandbox credentials anyone could get Sparks and passes without paying: never leave a public server in that state.

1. If JazzCash asks for a return URL, give `https://your-domain/api/v1/payments/jazzcash/return`.
2. **Sandbox test before launch (optional, recommended).** While the site is not yet open to the public, put the **sandbox** credentials in `JAZZCASH_MERCHANT_ID`, `JAZZCASH_PASSWORD` and `JAZZCASH_INTEGRITY_SALT`, leave `JAZZCASH_ENDPOINT` empty, set `PAYMENT_PROVIDER=live` and, temporarily, `ALLOW_JAZZCASH_SANDBOX=true`. Run `dp up -d` and buy a Sparks pack with a sandbox test wallet. Check the order in `/admin/orders` and on the money page of the owner console. (The secure-hash code still needs this check with real sandbox credentials, SPEC §7.)
3. **Go live.** Replace the three credentials with the **live** ones, set `JAZZCASH_ENDPOINT` to the live form URL, set `ALLOW_JAZZCASH_SANDBOX=false`, and run `dp up -d`. Make one small real purchase to confirm.

Easypaisa and card payments answer "provider unavailable" until a provider is added (owner task, SPEC §16).

### About mock providers

Development uses mock Instagram and mock payments. Production refuses to start with them unless `ALLOW_MOCK_PROVIDERS=true`. With that flag the server becomes a demo server: the mock sign-in and checkout pages are served as in development, and `seed-demo` may fill it with demo accounts (section 19). Job triggers and the other test-only routes stay switched off outside development. That flag lets anyone sign in as any creator and get Sparks without paying: keep it `false` on any server with real users.

## 12. Health checks and logs

**Is everything up?**

```bash
dp ps
```

`api`, `web`, `postgres` and `redis` have health checks; a service shows `(healthy)` when it passes and Docker restarts crashed services automatically. `migrate` should show `exited (0)`.

Detailed API check (Postgres and Redis reachable), from inside the stack:

```bash
dp exec web node -e "fetch('http://api:8080/health/ready').then(r => r.text()).then(console.log)"
# {"status":"ok","checks":{"postgres":"ok","redis":"ok"}}
```

**Logs** (each service keeps 5 files of 10 MB, then the oldest are deleted):

```bash
dp logs -f api                 # follow the API (JSON lines), Ctrl+C to stop
dp logs --since 1h web         # last hour of the website
dp logs --tail 100 caddy       # certificates, proxy errors
dp logs migrate                # what the last migration run did
dp logs backup                 # "backup ok: ..." every night
```

**Owner console** (`https://your-domain/owner`): the **Logs** page lists recent API warnings and errors with their request id (kept 7 days), and **System** shows database/Redis health, background job runs, version and uptime.

**Redis memory.** Redis holds sessions, rate limits and the console's traffic counters, capped at 320 MB. It never throws data away to make room (`noeviction`): when full it refuses new writes, so sign-ins fail with "service unavailable" and the API logs `OOM command not allowed`, instead of users being silently signed out or rate limits being reset. Check it now and then:

```bash
dp exec redis redis-cli info memory | grep -E '^(used_memory_human|maxmemory_human):'
dp exec redis redis-cli info stats | grep -E '^(evicted_keys|rejected_connections):'
```

`used_memory_human` should stay far below `maxmemory_human` (a few MB to tens of MB is normal) and `evicted_keys` should always be 0. If usage keeps growing, check the owner console's traffic page for a flood, and raise `--maxmemory` (plus the redis memory limit) in `infra/docker-compose.prod.yml` if the server has RAM to spare.

## 13. Backups and restore

### Automatic backups

The `backup` service dumps the database every night at 03:00 PKT (22:00 UTC) into the `backups` volume and keeps the newest 14 dumps (`collabseal-<time>.sql.gz`). It also takes one right after the first start.

```bash
dp exec backup ls -lh /backups           # list backups
dp logs backup | tail                     # "backup ok" or "BACKUP FAILED"
```

### Manual backup (always before an upgrade)

```bash
dp exec backup sh -c 'pg_dump --clean --if-exists --no-owner --no-privileges --compress=9 --file=/backups/manual-$(date -u +%Y%m%dT%H%M%SZ).sql.gz'
```

Manual dumps (`manual-*`) are never deleted automatically; remove old ones yourself.

### Copy backups off the server

Backups on the same server do not help if the server itself is lost. At least once a week, copy the newest dump to your laptop or to cloud storage:

```bash
# On the server: copy a dump out of the volume into your home folder
dp cp backup:/backups/collabseal-20261201T220000Z.sql.gz ~/
# On your laptop:
scp owner@your-server-ip:~/collabseal-20261201T220000Z.sql.gz .
```

(Tools such as `rclone` can automate an upload to Google Drive, Backblaze B2 or S3 with a daily cron job.)

### Restore

Restoring replaces the whole database with the dump. Anything written after the dump was taken is lost.

```bash
# 1. Stop the parts that write to the database
dp stop caddy web api

# 2. Load the dump (it drops and recreates every table first)
dp exec backup sh -c 'gunzip -c /backups/collabseal-20261201T220000Z.sql.gz | psql -v ON_ERROR_STOP=1 --quiet --output=/dev/null'

# 3. Start again (migrate runs first and applies anything newer than the dump)
dp up -d
```

To restore a dump from your laptop, copy it into the volume first: `dp cp ./collabseal-<time>.sql.gz backup:/backups/`.

## 14. Upgrades and migrations

Database migrations are part of the API image. The `migrate` service runs them (`server migrate`) every time you run `dp up -d`, before the API starts; when there is nothing new it finishes in a second. The API itself never migrates in production (`RUN_MIGRATIONS=false`).

Upgrade routine:

```bash
cd /opt/collabseal

# 1. Back up (section 13) and remember the current version
dp exec backup sh -c 'pg_dump --clean --if-exists --no-owner --no-privileges --compress=9 --file=/backups/manual-$(date -u +%Y%m%dT%H%M%SZ).sql.gz'
git rev-parse --short HEAD          # note this commit id

# 2. Keep the current images for a quick rollback
docker image tag collabseal-api:latest collabseal-api:previous
docker image tag collabseal-web:latest collabseal-web:previous

# 3. Get the new code and build
git pull
dp build

# 4. Migrate and restart (only changed containers are recreated)
dp up -d
dp ps
dp logs --tail 50 migrate api
```

Compare `.env.production.example` with your `.env.production` after pulling (`git diff <old commit> -- .env.production.example`) in case a release adds a variable.

To run migrations by hand: `dp run --rm migrate`.

**Clean up** old images now and then: `docker image prune` (removes untagged images only; your `latest` and `previous` tags stay).

## 15. Rollback

If the new version misbehaves:

**If the upgrade did not add a migration** (nothing new in `dp logs migrate`), go back to the previous images:

```bash
docker image tag collabseal-api:previous collabseal-api:latest
docker image tag collabseal-web:previous collabseal-web:latest
git checkout <old commit id>         # keep the compose files in step with the images
dp up -d
```

**If the upgrade added a migration**, the old version may not understand the new tables, and `migrate` refuses to run an older migration set against a newer database. Restore the backup you made before the upgrade (section 13, steps 1 and 2), then run the commands above. Data written since that backup is lost, so decide quickly.

When the problem is fixed, return to the latest code with `git checkout main && git pull` and upgrade again.

## 16. Security checklist

- [ ] Firewall allows only 22, 80 and 443 (`sudo ufw status`), and only `caddy` has `ports:` in the compose file.
- [ ] SSH: key login only, password login and root login disabled.
- [ ] Unattended security upgrades enabled; reboot now and then for kernel updates (`sudo reboot`; the stack starts again by itself).
- [ ] `.env.production` is `chmod 600`, never committed (it is gitignored), and saved in your password manager.
- [ ] All secrets freshly generated (`openssl rand`), none reused from `.env.example` or another project.
- [ ] `ALLOW_MOCK_PROVIDERS=false` and `ALLOW_JAZZCASH_SANDBOX=false`; `INSTAGRAM_PROVIDER=live` and `PAYMENT_PROVIDER=live` with the live JazzCash credentials and endpoint before opening to the public.
- [ ] The API runs with `APP_ENV=production` (the compose file sets it; check with `dp exec api printenv APP_ENV` if you changed anything).
- [ ] Owner console hashes generated for your own email and a long unique password, or left empty.
- [ ] Admin accounts use long unique passwords; remove admins you no longer need.
- [ ] Backups run every night (`dp logs backup`) and a recent copy is off the server. Test a restore on a spare machine once.
- [ ] HTTPS works and `http://` redirects to `https://` (Caddy does both). The site sends HSTS with `preload`; submit the domain at https://hstspreload.org only once you are sure every subdomain will always have HTTPS.
- [ ] Your Docker group membership is limited to you (it is root-equivalent).

## 17. Troubleshooting

| Symptom | Check |
|---|---|
| `required variable X is missing a value` | Fill `X` in `.env.production`; make sure you use `dp` (it passes `--env-file`). |
| `dp build` dies with `signal: 9`, `exit code: 137` or "Killed" | The server ran out of memory while compiling the API. Check that swap is on (`swapon --show`, section 4), close other heavy programs and run `dp build` again (finished steps are cached). |
| API keeps restarting | `dp logs --tail 50 api`. A configuration problem prints `invalid configuration:` followed by every bad variable. |
| `migrate` exited with an error, API not starting | `dp logs migrate`. A wrong `POSTGRES_PASSWORD` (changed after the first start) gives "password authentication failed": see below. |
| No HTTPS / certificate errors | `dp logs caddy`. DNS must point at this server (`dig +short your-domain`) and ports 80 + 443 must be open in the firewall and at your VPS provider. Let's Encrypt limits retries; wait an hour after many failures. |
| "502 Bad Gateway" | The API or website is down or still starting: `dp ps`, then `dp logs api web`. |
| Sign-in answers "service unavailable" | Redis is down, its password is wrong, or it is full (`OOM command not allowed` in `dp logs api`): `dp ps redis`, `dp logs redis`, and the memory check in section 12. |
| API refuses to start: JazzCash sandbox | `JAZZCASH_ENDPOINT` is empty or points at the sandbox. Set the live form URL (section 11). |
| Emails not arriving | Section 10; `dp logs api | grep -i -E "smtp|mail"`. |
| Server out of disk | `df -h`, `docker system df`; `docker image prune`, delete old `manual-*` backups. |

**Changing the database password after the first start:** `POSTGRES_PASSWORD` is only used when the database is created. To change it, first set the new password inside Postgres, then update the file:

```bash
 dp exec postgres psql -U dealpakki -d dealpakki -c "ALTER USER dealpakki PASSWORD 'new-hex-password'"
# then put the same value in POSTGRES_PASSWORD in .env.production and run:
dp up -d
```

## 18. Environment variable reference

Set in `.env.production` (see `.env.production.example` for the exact format):

| Variable | Required | Meaning |
|---|---|---|
| `DOMAIN` | yes | Your domain; the site runs at `https://DOMAIN`. Read by compose and Caddy. |
| `ACME_EMAIL` | yes | Email for Let's Encrypt notices. |
| `POSTGRES_PASSWORD` | yes | Database password (hex). |
| `REDIS_PASSWORD` | yes | Redis password (hex). |
| `TOKEN_ENCRYPTION_KEY` | yes | 32 random bytes, base64 (`openssl rand -base64 32`). Never change it once in use. |
| `SMTP_HOST`, `SMTP_PORT` | yes | Your SMTP provider. |
| `SMTP_TLS` | yes | `starttls` (587) or `tls` (465). `none` only for a relay on localhost. |
| `SMTP_USERNAME`, `SMTP_PASSWORD` | usually | SMTP credentials (set both or neither). |
| `EMAIL_FROM` | yes | Sender, `"Name <address@your-domain>"`. |
| `INSTAGRAM_PROVIDER` | yes | `live` (or `mock`, development only). |
| `INSTAGRAM_APP_ID`, `INSTAGRAM_APP_SECRET` | with `live` | From the Meta app. |
| `INSTAGRAM_REDIRECT_URI` | no | Default `https://DOMAIN/api/v1/auth/instagram/callback`; must be https. |
| `INSTAGRAM_GRAPH_VERSION` | no | Default `v23.0`. |
| `PAYMENT_PROVIDER` | yes | `live` (or `mock`, development only). |
| `JAZZCASH_MERCHANT_ID`, `JAZZCASH_PASSWORD`, `JAZZCASH_INTEGRITY_SALT` | with `live` | Live credentials from the JazzCash merchant portal (never sandbox ones on a public server). |
| `JAZZCASH_ENDPOINT` | with `live` | The live form URL (host `payments.jazzcash.com.pk`). Empty = sandbox, which production refuses. |
| `ALLOW_JAZZCASH_SANDBOX` | no | Default `false`. `true` only for a sandbox test before launch (section 11). |
| `ALLOW_MOCK_PROVIDERS` | no | Default `false`. Keep it (`true` only on a demo server, section 19). |
| `PLATFORM_ADMIN_EMAIL_HASH`, `PLATFORM_ADMIN_PASSWORD_HASH` | no | Owner console login (both or neither), from `platform-admin-hash`. |
| `RUST_LOG` | no | API log level, default `info,tower_http=info,sqlx=warn`. |
| `DATABASE_MAX_CONNECTIONS` | no | API connection pool size, default 10. |
| `APP_BASE_URL` | no | Default `https://DOMAIN`. Set only if the site address differs (e.g. `https://www.DOMAIN`). |

Set by `infra/docker-compose.prod.yml` (do not put them in the file):

| Variable | Value | Why |
|---|---|---|
| `APP_ENV` | `production` | **Required.** Turns on every production rule (Secure cookies, no dev keys, no mock providers or JazzCash sandbox, TLS for SMTP, https site address). Also the API image's default. Without it the API runs in development mode. |
| `DATABASE_URL` | `postgres://dealpakki:$POSTGRES_PASSWORD@postgres:5432/dealpakki` | The bundled Postgres. |
| `REDIS_URL` | `redis://:$REDIS_PASSWORD@redis:6379` | The bundled Redis. |
| `API_BIND_ADDR` | `0.0.0.0:8080` | Inside the container network only. |
| `TRUST_PROXY` | `true` | Caddy is the only way in and passes the real client IP in `X-Forwarded-For` (used for rate limits). |
| `RUN_MIGRATIONS` | `false` | The `migrate` service runs migrations before the API starts. |
| `API_INTERNAL_URL` (web) | `http://api:8080` | Where the website's server calls the API. |
| `NEXT_PUBLIC_SITE_URL` (web build) | `https://DOMAIN` | Canonical links and social previews; baked in at build time, so rebuild (`dp build web`) after changing the domain. |

## 19. Deploying with Dokploy (demo server)

[Dokploy](https://dokploy.com) runs the stack from `infra/docker-compose.dokploy.yml`. Use it for a **demo or test server**: mock Instagram sign-in, mock payments, demo data and no email. Dokploy's own Traefik is the edge (it owns ports 80/443 and gets the certificate), so this file has no Caddy. The browser's `/api/*` calls reach the API through the Next.js rewrite, so the site needs only **one** domain.

**Dokploy settings** (a "Docker Compose" service, provider GitHub, your branch):

| Setting | Value |
|---|---|
| Compose Path | `./infra/docker-compose.dokploy.yml` |
| Environment | the block below. Dokploy writes it to `infra/.env`; compose and every API container read it. |
| Domains | one domain: service `web`, container port `3000`, path `/`, HTTPS on, certificate Let's Encrypt. Point the domain's DNS A record at the server first. |
| Auto Deploy | on: every push to the branch rebuilds and redeploys. |

**Environment** (generate your own secrets: `openssl rand -hex 32` for the two passwords, `openssl rand -base64 32` for the key; owner hashes as in section 8.2):

```bash
DOMAIN=demo.example.com
POSTGRES_PASSWORD=<openssl rand -hex 32>
REDIS_PASSWORD=<openssl rand -hex 32>
RUST_LOG=info,tower_http=info,sqlx=warn
DATABASE_MAX_CONNECTIONS=10
ARGON2_MAX_CONCURRENCY=3
TOKEN_ENCRYPTION_KEY=<openssl rand -base64 32>
# No email on a demo server: nothing listens here, sends fail quietly (one log line each).
SMTP_HOST=localhost
SMTP_PORT=1025
SMTP_TLS=none
EMAIL_FROM="CollabSeal <no-reply@example.com>"
# Demo mode: anyone can sign in as any creator and "pay" without paying.
INSTAGRAM_PROVIDER=mock
PAYMENT_PROVIDER=mock
ALLOW_MOCK_PROVIDERS=true
# Demo data on every deploy (idempotent). ADMIN_PASSWORD must not be the dev default.
SEED_DEMO_DATA=true
ADMIN_EMAIL=admin@demo.pk
ADMIN_PASSWORD=<a long password>
# Optional owner console (/owner/signin), from platform-admin-hash; keep the quotes.
PLATFORM_ADMIN_EMAIL_HASH=<64 hex>
PLATFORM_ADMIN_PASSWORD_HASH='<$argon2id$...>'
```

**What runs.** `migrate` applies migrations, then `seed` runs `server seed-demo` when `SEED_DEMO_DATA=true` (its log, in Dokploy's Logs tab, prints the demo logins), and `api` and `web` start. `seed` refuses a deployed server unless `ALLOW_MOCK_PROVIDERS=true`, `INSTAGRAM_PROVIDER=mock` and an `ADMIN_PASSWORD` of its own are set; a failed seed never blocks the site. Demo logins: brands `brand1@demo.pk` … `brand4@demo.pk` / `DealPakki-demo-1`; creators through "Continue with Instagram" with a seeded username such as `ayesha.threads`; the admin from `ADMIN_EMAIL` / `ADMIN_PASSWORD`.

**Without email** brands that sign up themselves cannot verify their address, so they cannot send offers, buy or post campaigns. Use the seeded brands (already verified), or verify a new brand by hand from the server: `docker exec -it <postgres container> psql -U dealpakki -c "UPDATE users SET email_verified_at = now() WHERE email = 'new@brand.pk'"`.

**Client IPs.** The API keeps `TRUST_PROXY=true`: Traefik replaces any client-sent `X-Forwarded-For` with the real client IP, and the Next.js rewrite passes it through, so rate limits count each visitor separately. If the domain sits behind Cloudflare's proxy (orange cloud), every visitor shows up as a Cloudflare IP: use "DNS only" for this record.

**Going real later.** Switch to live providers and real SMTP (section 10 and 11), set `ALLOW_MOCK_PROVIDERS=false` and `SEED_DEMO_DATA=false`, and start from a fresh database (or delete the demo accounts): the demo passwords are public.

