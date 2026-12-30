# Production Deployment Guide

This document describes deploying the blog to a DigitalOcean production environment.

## Architecture Overview

-   **Application**: Rust and Leptos application on DigitalOcean App Platform.
-   **Database**: A self-hosted SurrealDB instance on a dedicated DigitalOcean Droplet.
-   **Domain**: `alexthola.com`, managed via NameCheap.
-   **Estimated Monthly Cost**: ~$26 ($12 app, $12 Droplet, $2.40 backups).

## Prerequisites

-   A DigitalOcean account with billing enabled.
-   A registered domain name.
-   The project source code hosted in a GitHub repository.
-   `doctl` (DigitalOcean CLI) installed locally (optional, but recommended).

## Part 1: Database Setup (SurrealDB Droplet)

The recommended setup for the SurrealDB Droplet uses the provided `cloud-init` script, automating installation and initial configuration.

### Droplet Configuration

-   **Image**: Ubuntu 22.04 LTS
-   **Plan**: Basic, $12/month (2GB RAM, 1 vCPU, 50GB SSD). The 1GB plan is not recommended as it can lead to out-of-memory errors.
-   **Region**: New York (NYC3) or the same region as your App Platform application.
-   **Authentication**: Add your SSH key.
-   **Backups**: Enable weekly backups. Rolling back a bad change to the data relies on them.
-   **User Data**: In the "Advanced Options" section, check "User data" and paste the `cloud-init` script below.

### Cloud-Init Script

This script automates SurrealDB installation, service configuration, and basic security hardening.

```yaml
#cloud-config
package_update: true
package_upgrade: true
packages:
  - curl
  - ufw
  - fail2ban
runcmd:
  # One command, so that a file with the wrong checksum is not installed.
  - |
    curl -fsSL https://download.surrealdb.com/v4.1.6/surreal-v4.1.6.linux-amd64.tgz -o /tmp/surreal.tgz &&
    echo "691ce7915ef2f4e4fb6f6bd2fa83e17a10e1a7a85f2016369b26bc6b9cdda759  /tmp/surreal.tgz" | sha256sum --check &&
    tar -xzf /tmp/surreal.tgz -C /usr/local/bin surreal
  - chmod 755 /usr/local/bin/surreal
  - rm /tmp/surreal.tgz
  - useradd -r -s /bin/false surrealdb
  - mkdir -p /var/lib/surrealdb
  - chown surrealdb:surrealdb /var/lib/surrealdb
  - chmod 700 /var/lib/surrealdb
write_files:
  - path: /etc/systemd/system/surrealdb.service
    content: |
      [Unit]
      Description=SurrealDB Database
      After=network.target
      [Service]
      Type=simple
      User=surrealdb
      Group=surrealdb
      EnvironmentFile=/etc/surrealdb/env
      ExecStart=/usr/local/bin/surreal start \
        --bind 127.0.0.1:8000 \
        --log info \
        surrealkv:///var/lib/surrealdb/data
      Restart=always
      RestartSec=10
      [Install]
      WantedBy=multi-user.target
system_info:
  default_user:
    name: admin
final_message: "Droplet setup is complete. SSH into the Droplet to set the database password and configure the firewall."
```

### Upgrading SurrealDB (2.x to 4.x)

The application pins the `surrealdb` client to 4.1.6. A 4.x client cannot talk
to a 2.x server (both the protocol and the on-disk storage format changed), so
an existing droplet must be upgraded to 4.x **in the same change window as the
4.x application deploy**. Upgrading the droplet ahead of the app deploy takes
the live site down, because the currently deployed 2.x app cannot reach a 4.x
server.

Because the storage format changed, export on 2.x and re-import on 4.x rather
than swapping the binary in place. Merging to `master` deploys the application
straight away, so run the first script well before that. It leaves the live
database running.

**Before you start:** the new service listens on `127.0.0.1` only, behind
Caddy. Check that `SURREAL_ADDRESS` in App Platform is
`https://db.YOUR_DOMAIN:8443` and that `https://db.YOUR_DOMAIN:8443/health`
answers. If the application still uses the private address on port 8000, set up
[Caddy](#part-1b-tls-reverse-proxy-caddy) first, or it loses the database.

Save each script on the droplet and run it as root with `bash`. Do not paste the
lines into a shell: a failure must stop the script, not close your session. `NS`
and `DB` must match `SURREAL_NS` and `SURREAL_DB` in App Platform. They are not
in `/etc/surrealdb/env`, and an export with the wrong names succeeds but is
empty.

The scripts apply the migrations of the version you are about to deploy. Copy
them to the droplet from a checkout of that version, and install `jq` there:

```bash
ssh root@YOUR_DROPLET_IP 'apt-get install -y jq && mkdir -p /root/blog'
scp -r migrations scripts root@YOUR_DROPLET_IP:/root/blog/
```

SurrealDB 4 needs glibc 2.34 or later, which Ubuntu has had since 22.04. Check
the droplet with `ldd --version`.

`/root/upgrade-1-prepare.sh` installs 4.1.6 beside the old binary, exports the
live data and rehearses the import and the migrations:

```bash
#!/bin/bash
set -euo pipefail
set -a; source /etc/surrealdb/env; set +a
NS=production; DB=alexthola_blog
OLD=/root/.surrealdb/surreal   # the 2.x binary the service runs now
NEW=/usr/local/bin/surreal-4.1.6

# 1. Install 4.1.6 beside the old binary.
curl -fsSL https://download.surrealdb.com/v4.1.6/surreal-v4.1.6.linux-amd64.tgz -o /tmp/surreal.tgz
echo "691ce7915ef2f4e4fb6f6bd2fa83e17a10e1a7a85f2016369b26bc6b9cdda759  /tmp/surreal.tgz" | sha256sum --check
mkdir -p /tmp/surreal-4 && tar -xzf /tmp/surreal.tgz -C /tmp/surreal-4
install -m 755 /tmp/surreal-4/surreal "$NEW"

# 2. Export from the running 2.x server. Later versions renamed `string::is::email` to
#    `string::is_email`, so fix the schema lines and leave the posts alone.
"$OLD" export --endpoint http://127.0.0.1:8000 \
  --user "$SURREAL_USER" --pass "$SURREAL_PASS" --ns "$NS" --db "$DB" \
  /root/backup-2x.surql
sed '/^DEFINE /s/string::is::/string::is_/g' /root/backup-2x.surql > /root/import-4x.surql
grep -q '^INSERT' /root/import-4x.surql || { echo "The export is empty: check NS and DB"; exit 1; }

# 3. Rehearse on a throwaway 4.1.6 server.
"$NEW" start --user root --pass rehearsal --bind 127.0.0.1:8001 memory &
trap "kill $!" EXIT
sleep 5
"$NEW" import --endpoint http://127.0.0.1:8001 --user root --pass rehearsal \
  --ns "$NS" --db "$DB" /root/import-4x.surql
login=root:rehearsal
posts() {
  curl -fsS -u "$login" -H 'Accept: application/json' \
    -H "Surreal-NS: $NS" -H "Surreal-DB: $DB" http://127.0.0.1:8001/sql \
    --data 'SELECT title, slug, created_at, updated_at FROM post ORDER BY slug;' |
    jq -c '.[0].result'
}
before=$(posts)
SURREAL_ADDRESS=http://127.0.0.1:8001 SURREAL_NS=$NS SURREAL_DB=$DB \
  SURREAL_ROOT_USER=root SURREAL_ROOT_PASS=rehearsal \
  /root/blog/scripts/apply_migrations.sh
[ "$before" = "$(posts)" ] || { echo "The migrations changed addresses or dates of posts"; exit 1; }
echo "Ready to upgrade"
```

If it ends with `Ready to upgrade`, save the systemd unit from the cloud-init
script above as `/root/surrealdb-4x.service`, without the indentation. It runs
`/usr/local/bin/surreal` on `surrealkv:///var/lib/surrealdb/data`.

Then start the change window. Posts edited since the export are not in it, so
run the first script again if there were any. `/root/upgrade-2-switch.sh` stops
2.x and starts 4.1.6 with the data:

```bash
#!/bin/bash
set -euo pipefail
set -a; source /etc/surrealdb/env; set +a
NS=production; DB=alexthola_blog
NEW=/usr/local/bin/surreal-4.1.6
UNIT=/etc/systemd/system/surrealdb.service

# Stop before touching the live database if anything is missing.
test -x "$NEW"
test -s /root/import-4x.surql
test -x /root/blog/scripts/apply_migrations.sh
grep -q 'surrealkv:///var/lib/surrealdb/data$' /root/surrealdb-4x.service
test ! -e /root/surrealdb-2x.service   # left by an earlier run: roll back first
test ! -e /var/lib/surrealdb/data   # left by an earlier run: delete it first

# 4. Stop 2.x. Its data in /var/lib/surrealdb/data.db stays where it is.
cp -a "$UNIT" /root/surrealdb-2x.service
systemctl stop surrealdb

# 5. Start 4.1.6 on an empty data directory.
install -m 755 "$NEW" /usr/local/bin/surreal
install -m 644 /root/surrealdb-4x.service "$UNIT"
systemctl daemon-reload
systemctl enable --now surrealdb
for _ in $(seq 30); do
  curl -fs http://127.0.0.1:8000/health && break
  sleep 1
done

# 6. Import, migrate, then print the counts to compare with the old site.
/usr/local/bin/surreal import --endpoint http://127.0.0.1:8000 \
  --user "$SURREAL_USER" --pass "$SURREAL_PASS" --ns "$NS" --db "$DB" \
  /root/import-4x.surql
SURREAL_ADDRESS=http://127.0.0.1:8000 SURREAL_NS=$NS SURREAL_DB=$DB \
  SURREAL_ROOT_USER=$SURREAL_USER SURREAL_ROOT_PASS=$SURREAL_PASS \
  /root/blog/scripts/apply_migrations.sh
curl -fsS -u "$SURREAL_USER:$SURREAL_PASS" -H 'Accept: application/json' \
  -H "Surreal-NS: $NS" -H "Surreal-DB: $DB" http://127.0.0.1:8000/sql \
  --data 'SELECT count() FROM post GROUP ALL; SELECT count() FROM reference GROUP ALL;'
```

Then deploy the application.

To roll back, stop the service, move `/root/surrealdb-2x.service` back to
`/etc/systemd/system/surrealdb.service`, run `systemctl daemon-reload` and start
it again. The 2.x binary and data are untouched. Before another attempt, delete
`/var/lib/surrealdb/data`, or the import adds to the half-finished one. Redeploy the previous application version as well.

### Post-Provisioning Steps

After Droplet creation, SSH in to complete setup.

**1. Set the Database Password**

Generate a secure password and store it in a restricted environment file. Never put credentials directly in `ExecStart`, since they appear in `ps aux` output.

```bash
# Generate a password
PASSWORD=$(openssl rand -base64 32)

# Create env file with restricted permissions
sudo mkdir -p /etc/surrealdb
sudo tee /etc/surrealdb/env > /dev/null <<EOF
SURREAL_PASS=$PASSWORD
SURREAL_USER=root
EOF
sudo chmod 600 /etc/surrealdb/env
sudo chown root:surrealdb /etc/surrealdb/env

# Start the service now and after every reboot
sudo systemctl daemon-reload
sudo systemctl enable surrealdb
sudo systemctl restart surrealdb

# Verify password is NOT visible in process args
ps aux | grep surreal | grep -v grep
```

**2. Configure the Firewall**

Caddy (set up in Part 1b) runs on the same droplet and reaches SurrealDB at `127.0.0.1:8000`, so port 8000 stays bound to loopback and is never exposed on any external interface. Public ingress is limited to SSH for admins and Caddy's ACME and HTTPS listener.

> **Lockout safeguard**: before running `ufw enable`, open a second SSH session in a separate terminal and confirm it stays connected. If you typo `YOUR_ADMIN_IP`, the existing session keeps you in until you fix the rule; without that, recovery requires the DigitalOcean web console.

```bash
# Allow SSH from your trusted source IPs only (not Anywhere)
sudo ufw allow from YOUR_ADMIN_IP to any port 22

# Allow Caddy's ACME HTTP-01 challenge and HTTPS listener (configured in Part 1b)
sudo ufw allow 80/tcp comment 'Caddy ACME'
sudo ufw allow 8443/tcp comment 'Caddy HTTPS for SurrealDB proxy'

# SurrealDB on port 8000 needs no rule: the systemd unit binds to 127.0.0.1,
# which is what Caddy uses.

# Enable the firewall
sudo ufw enable
```

The database setup is now complete.

## Part 1 (Alternative): Manual Database Setup

If you prefer manual Droplet configuration over the cloud-init script, create a Droplet with the specifications above (without user data) and run these steps. The manual path replaces only the **service install and systemd unit**. You still need Part 1, Post-Provisioning Steps 1-2 (password and firewall) and all of Part 1b (Caddy and TLS) before any client can reach the database.

**1. Install SurrealDB**

```bash
ssh root@YOUR_DROPLET_IP
curl -fsSL https://download.surrealdb.com/v4.1.6/surreal-v4.1.6.linux-amd64.tgz -o /tmp/surreal.tgz
echo "691ce7915ef2f4e4fb6f6bd2fa83e17a10e1a7a85f2016369b26bc6b9cdda759  /tmp/surreal.tgz" | sha256sum --check &&
  tar -xzf /tmp/surreal.tgz -C /usr/local/bin surreal && chmod 755 /usr/local/bin/surreal
```

**2. Create Service User**

```bash
useradd -r -s /bin/false surrealdb
mkdir -p /var/lib/surrealdb
chown surrealdb:surrealdb /var/lib/surrealdb
chmod 700 /var/lib/surrealdb
```

**3. Configure and Start the Service**

Create the systemd service file `/etc/systemd/system/surrealdb.service` with the same content as in the `cloud-init` script, then create the `/etc/surrealdb/env` credentials file as described in **Post-Provisioning Steps 1** above.

```bash
sudo systemctl daemon-reload
sudo systemctl enable --now surrealdb
```

**4. Finish provisioning**

Before continuing to Part 1b, run **Post-Provisioning Steps 1-2** (password and firewall) from the cloud-init flow above. The service cannot start without the password file, and the firewall limits what else is reachable on the droplet.

## Part 1b: TLS Reverse Proxy (Caddy)

The blog reaches SurrealDB over public HTTPS, through a Caddy reverse proxy that terminates TLS on the droplet. Anyone can reach that port, so the SurrealDB password protects the data. This setup does not use App Platform's VPC support.

### 1. Add DNS record

Point a subdomain (e.g. `db.alexthola.com`) at the droplet's public IP:

```bash
doctl compute domain records create alexthola.com \
  --record-type A --record-name db \
  --record-data YOUR_DROPLET_PUBLIC_IP --record-ttl 300
```

### 2. Install Caddy

These commands require root. Run them as `root` (e.g. `sudo -i`) or prefix each with `sudo`:

```bash
sudo apt-get install -y debian-keyring debian-archive-keyring apt-transport-https
curl -1sLf 'https://dl.cloudsmith.io/public/caddy/stable/gpg.key' \
  | sudo gpg --dearmor -o /usr/share/keyrings/caddy-stable-archive-keyring.gpg
curl -1sLf 'https://dl.cloudsmith.io/public/caddy/stable/debian.deb.txt' \
  | sudo tee /etc/apt/sources.list.d/caddy-stable.list > /dev/null
sudo apt-get update && sudo apt-get install -y caddy
```

The HTTP-01 ACME challenge requires port 80 reachable from the public internet. That's the rule added in **Part 1, Post-Provisioning Step 2**. Without it, Caddy will fail to issue the certificate on first start.

### 3. Write `/etc/caddy/Caddyfile`

```caddy
{
  email YOUR_EMAIL_FOR_ACME
}

db.YOUR_DOMAIN:8443 {
  reverse_proxy http://127.0.0.1:8000
}
```

### 4. Start and verify

```bash
sudo systemctl enable --now caddy

# Confirm cert issuance and reverse proxy reachability
sudo journalctl -u caddy -n 50 | grep -i 'certificate obtained'
curl -v https://db.YOUR_DOMAIN:8443/health   # expect HTTP/2 200
```

The application talks to SurrealDB over a WebSocket at `wss://db.YOUR_DOMAIN:8443/rpc`. Keep `https://` in `SURREAL_ADDRESS`: the migration script uses the same address. `reverse_proxy` passes WebSockets through without extra settings.

Let's Encrypt issues the certificate via HTTP-01 on port 80 (opened in step 2 of Part 1). Renewal happens automatically. If port 80 is ever blocked or DNS changes, the cert will silently expire after ~30 days, so revisit this verification step whenever droplet networking changes.

## Part 2: Application Deployment

Once the database is running, deploy the application on the DigitalOcean App Platform.

### 1. Create the App

1.  In the DigitalOcean console, navigate to **Apps** and click **Create App**.
2.  Select your GitHub repository (`athola/blog`) and the `master` branch.
3.  Enable **Autodeploy** to automatically redeploy on pushes to `master`.
4.  DigitalOcean will detect the `Dockerfile` and configure the application.
    Ensure the service uses the Dockerfile build type (not a buildpack).

### 2. Configure the App

-   **Name**: `alexthola-blog`, as in `.do/app.yaml`. The commands in `.claude/commands` look the app up by this name.
-   **Region**: Match the database droplet's region.
-   **Instance Size**: `.do/app.yaml` uses `professional-xs`. A Basic size also works.
-   **Health check**: Set the path to `/ready`, so that visitors reach an instance only once it has its database. If you also set a liveness check, use `/health`: a restart does not help when the database is down.
-   **HTTP Port**: Set to `8080`.

### 3. Set Environment Variables

Add these in the app's settings. Mark every name and password as **encrypted**.

```
RUST_ENV=production
LEPTOS_SITE_ADDR=0.0.0.0:8080
LEPTOS_SITE_ROOT=site
LEPTOS_HASH_FILES=true
SURREAL_ADDRESS=https://db.YOUR_DOMAIN:8443
SURREAL_NS=production
SURREAL_DB=alexthola_blog
SURREAL_ROOT_USER=root
SURREAL_ROOT_PASS=YOUR_SECURE_PASSWORD
SMTP_HOST=smtp.example.com
SMTP_USER=you@example.com
SMTP_PASSWORD=YOUR_MAIL_PASSWORD
```

**Notes**:
- `RUST_ENV=production` turns on the strict security headers. The server then refuses to start without a database login. The Docker image sets it too.
- Browsers remember the HTTPS header for a year. Turn production mode on only when the domain serves HTTPS for good.
- Without the three `SMTP_` variables the site runs, but the contact form cannot send.
- `ACTIVITY_API_KEY` allows creating notes over HTTP. Leave it out to refuse every such request.
- **A push does not apply changes to `.do/app.yaml`.** Set new variables in the dashboard, or with `doctl apps update` and a spec that starts from `doctl apps spec get`.
- `SURREAL_ADDRESS` points at the Caddy reverse proxy set up in Part 1b. TLS is terminated on the droplet. SurrealDB auth (`SURREAL_ROOT_USER`/`SURREAL_ROOT_PASS`) gates access.
- `/notes` and `/references` show outside activity once these are set: `GITHUB_ACTIVITY_USER` for GitHub, and `X_USER_ID` with `X_BEARER_TOKEN` (as `type: SECRET`) for X. See [Activity Sync](wiki/Architecture.md#activity-sync) for what is stored and what X charges for.
- `.do/app.yaml` starts `/app/blog` directly. `scripts/tunnel.sh`, the default command of the image, is for running it elsewhere behind an SSH tunnel.

### 4. Deploy

Click **Create Resources**. The initial build and deployment will take 10-15 minutes.

### 5. Configure DNS

After the app is live, point your domain to it.

1.  In your app's **Settings** tab, go to the **Domains** section and add your custom domain (e.g., `alexthola.com`).
2.  Follow the instructions to configure your DNS records. The recommended approach is to use DigitalOcean's nameservers. In your domain registrar's dashboard (e.g., NameCheap), change the nameservers to `ns1.digitalocean.com`, `ns2.digitalocean.com`, and `ns3.digitalocean.com`.
3.  In the DigitalOcean **Networking** tab, ensure you have an `A` record for your root domain (`@`) pointing to your app, and a `CNAME` record for `www` pointing to the root domain (`@`).

### 6. Initialize the Database

Apply the schema from your own computer, in a checkout of the deployed version.
It needs `curl` and `jq`, and is safe to run again:

```bash
export SURREAL_ADDRESS="https://db.YOUR_DOMAIN:8443"
export SURREAL_NS="production"
export SURREAL_DB="alexthola_blog"
export SURREAL_ROOT_USER="root"
export SURREAL_ROOT_PASS="YOUR_SECURE_PASSWORD"
scripts/apply_migrations.sh
```

The script stops at the first statement that fails. Do not use `surreal sql` or
`surreal import` instead: the first hides failed statements, and the second
skips events.

**Note**: SurrealDB on port 8000 is bound to `127.0.0.1` and not opened in UFW, so direct `http://PUBLIC_IP:8000` connections are unreachable from off-droplet. Run all admin traffic through the public Caddy endpoint (`db.YOUR_DOMAIN:8443`) or SSH into the droplet and run `surreal sql` locally against `http://localhost:8000`.

## Troubleshooting Guide

### SSH Permission Denied

If you cannot SSH into the Droplet (`Permission denied (publickey)`), reset the root password.

1.  In the DigitalOcean console, go to your **Droplet > Access**.
2.  Click **Reset Root Password** and check your email for a temporary password.
3.  Log in as `root` using the temporary password. You will be prompted to set a new one.

To avoid this, always add your SSH key during Droplet creation.

### Cloud-Init Failures

If automated setup fails, check logs to diagnose the issue.

```bash
# Check the status of the cloud-init service
cloud-init status

# Review the output logs for errors
sudo cat /var/log/cloud-init-output.log
```

If necessary, you can run the setup steps manually by following the instructions in the "Manual Database Setup" section.

### Application Fails to Start

Check the application's runtime logs for errors. You can do this in the DigitalOcean console (**App > Logs > Runtime Logs**) or via `doctl`.

```bash
doctl apps logs <YOUR_APP_ID> --type=run --follow
```

The server reports what is wrong with its settings when it starts. Common causes:
-   Missing or incorrect environment variables.
-   Database connection failure (check firewall and `SURREAL_ADDRESS`).
-   Incorrect port binding (the application must bind to `0.0.0.0:8080`).

### Database Connection Errors

1.  **Verify the service is running** on the Droplet.
    ```bash
    ssh root@YOUR_DROPLET_IP
    systemctl status surrealdb
    ```
2.  **Check the service logs** for errors.
    ```bash
    journalctl -u surrealdb -n 50
    ```
3.  **Test the health endpoint**. From the Droplet, you should be able to connect to the database.
    ```bash
    curl http://localhost:8000/health
    ```
    If this fails, the database service is not running correctly. If it succeeds, check Caddy with `curl https://db.YOUR_DOMAIN:8443/health` from your own computer, then `SURREAL_ADDRESS` in App Platform.

### Domain Not Propagating

DNS changes can take time to propagate. Use `dig` to check the status.

```bash
# Should return the IP of your DigitalOcean app
dig your-domain.com +short

# Should return the DigitalOcean nameservers
dig NS your-domain.com +short
```

If the issue persists after several hours, double-check the DNS records in your DigitalOcean networking panel.

## Operations and Maintenance

### Security

-   **Database**: SurrealDB binds to `127.0.0.1:8000` on the droplet and is reachable only via the Caddy reverse proxy on `:8443`, gated by `SURREAL_ROOT_USER`/`SURREAL_ROOT_PASS`. Use a strong generated password, rotated quarterly.
-   **Application**: App Platform provides automatic HTTPS, DDoS mitigation, and a managed runtime.
-   **Secrets**: Credentials not stored in repository; managed as encrypted environment variables in App Platform.

### Routine Maintenance

**Monthly Tasks**
-   Review application and database logs for unusual activity.
-   Update dependencies with `cargo update` and run `make test` and `make security` before deploying.
-   Verify that database backups are being created successfully.

**Quarterly Tasks**
-   Perform a security audit of the application and its dependencies.
-   Rotate the database password and update the `SURREAL_ROOT_PASS` environment variable.
-   Review monthly costs and adjust resources as needed.

### Useful Commands

```bash
# View application logs
doctl apps logs <APP_ID> --type=run --follow

# Restart the application
doctl apps restart <APP_ID>

# Create a manual database backup
surreal export --endpoint $SURREAL_ADDRESS --user $SURREAL_ROOT_USER --pass $SURREAL_ROOT_PASS --ns $SURREAL_NS --db $SURREAL_DB backup.surql

# List droplets by tag
doctl compute droplet list --tag-name blog

# Access droplet metadata (from the droplet itself)
curl http://169.254.169.254/metadata/v1/id
```

## Deployment Notes

### Key Learnings

-   **Droplet Sizing**: The $12/month Droplet (2GB RAM) is recommended; the 1GB option can cause out-of-memory errors.
-   **Build Optimization**: The `Dockerfile` uses `CARGO_BUILD_JOBS=2` to limit parallel rustc instances and purges the `target/` directory before Kaniko's filesystem snapshot. Without this, the multi-GB build cache causes DO's builder to run out of memory.
-   **CSS Hashing**: `LEPTOS_HASH_FILES` overrides `hash-files` in Cargo.toml, both when building and when running. If the two differ, the CSS answers 404.
-   **DNS Propagation**: DNS changes can take up to two hours to fully propagate.

### Cost and Scaling

| Service                      | Monthly Cost |
| ---------------------------- | ------------ |
| App Platform                 | $12.00       |
| SurrealDB Droplet            | $12.00       |
| Droplet Backups              | $2.40        |
| **Total**                    | **$26.40**   |

Consider upgrading resources when:
-   Sustained CPU usage above 70% on the app.
-   Sustained memory usage above 80% on the Droplet.
-   Consistently slow database queries.
