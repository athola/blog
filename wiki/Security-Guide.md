# Security Guide

To report a vulnerability, see the [Security Policy](../SECURITY.md).

## Application

-   **Security headers**: `server/src/security.rs` adds them to every response. The content security policy allows only this site's own scripts and fonts, but it still allows inline scripts, which Leptos needs. With `RUST_ENV=production` browsers are also told to use HTTPS for a year.
-   **Rate limit**: Each address may make 100 requests a minute, and send the contact form 10 times in 10 minutes. After that it gets 429 with `Retry-After`. Files under `/pkg`, `/public` and `/fonts` are not counted. The counts are kept in memory, per instance.
-   **Text on pages**: Leptos escapes text. Post bodies are the exception: they are inserted as HTML, so only people you trust may write posts.
-   **Queries**: Values are always passed as parameters, never pasted into a query.
-   **Unpublished posts**: No page, feed or endpoint shows them. The note that announced a post stays when you take the post back. Remove it with `DELETE activity WHERE source = "https://alexthola.com/post/<slug>"`.
-   **Creating notes over HTTP**: `/api/activities/create` needs the key in `ACTIVITY_API_KEY`. Without that setting every request is refused.
-   **Messages to visitors**: A failed query or a failed mail is logged. The visitor gets a fixed text.

## Database

The app reaches SurrealDB over public HTTPS at `db.<domain>:8443`, through Caddy
on the droplet. **Anyone can reach that port, so the SurrealDB password is what
protects the data.** Generate it with `openssl rand -base64 32`, and change it
if it may have leaked.

SurrealDB itself listens on `127.0.0.1:8000`, and `ufw` opens only SSH, port 80
for certificates, and 8443. [`DEPLOYMENT.md`](../DEPLOYMENT.md) has the commands.

Droplet backups are weekly on the plan in that guide. Make your own with
`surreal export` before a risky change.

## Secrets

Local settings go in `.env`, which Git ignores. Production settings are encrypted
variables in App Platform. `.env.example` explains them.

`secrets-scan.yml` runs [gitleaks](https://github.com/gitleaks/gitleaks) over the
whole history on every pull request, on `master` and weekly. Run the same scan
with `./scripts/run_secret_scan.sh`. A secret that was pushed must be replaced;
removing the commit is not enough.

## Dependencies

`audit.yml` runs `cargo audit` when `Cargo.lock` changes and weekly. A known
vulnerability fails it unless `.cargo/audit.toml` lists it with the reason it
does not apply. Run it with `make security`.

## What CI does not do

DigitalOcean deploys every push to `master` by itself. The GitHub workflows run
alongside and **do not stop a deployment**. To make them count, require their
checks on `master` in the repository settings, so that nothing reaches the branch
without them.
