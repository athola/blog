---
name: deployment-debugging
description: Use when diagnosing DigitalOcean App Platform deployment failures, CSS/asset issues, SurrealDB connectivity problems, or Docker build OOM errors
---

# Blog Deployment Debugging

## How it fits together

- **App Platform** builds the `Dockerfile` and runs `/app/blog` for every push to `master`. No GitHub workflow has to pass first.
- **SurrealDB** runs on a droplet and listens on `127.0.0.1:8000`. Caddy on the same droplet serves it at `https://db.<domain>:8443`, where the app connects with a WebSocket.
- **CSS, JS and WASM** are in `target/site/pkg/` locally and `/app/site/pkg/` in the image, served at `/pkg`. Their names contain a hash, listed in `hash.txt` next to the server binary.

## Common problems

### CSS answers 404 ("MIME type ('') is not a supported stylesheet MIME type")
- **Cause**: The page links `/pkg/blog.css` but the file is `blog.HASH.css`, or the other way round. `LEPTOS_HASH_FILES` overrides `hash-files` in `[[workspace.metadata.leptos]]` of `Cargo.toml`, both when building and when running.
- **Check**: `scripts/check_site.sh SITE_URL "TITLE OF A POST"` requests every linked file.
- **Fix**: Use the same value for the build and at run time. The Dockerfile sets both.

### Build runs out of memory
- **Symptom**: `BuildJobTerminated` or "resource exhaustion" in the deployment details.
- **Check**: `doctl apps get-deployment APP_ID DEPLOY_ID --output json | jq '.[0].progress.summary_steps'`
- **Fix**: `CARGO_BUILD_JOBS=2` in the Dockerfile limits parallel compilers. The Dockerfile also deletes `target/` before the file system is saved.

### Every page answers 503
- **Meaning**: `/health` answers 200 but `/ready` and the pages answer 503 until the database is connected.
- **Check**: The run log names the reason. Then try `curl https://db.DOMAIN:8443/health`. On the droplet, use `systemctl status surrealdb caddy`, and `tcpdump -i eth0 port 8443 -nn` to see whether requests arrive.
- **Version**: A 4.x app cannot talk to a 2.x server. See "Moving from SurrealDB 2.x to 4.x" in `DEPLOYMENT.md`.

### Secrets are lost after a spec update
- **Symptom**: The log shows `${SURREAL_ADDRESS}` literally, or a setting is missing.
- **Cause**: `doctl apps update --spec` replaces the whole spec, and does not fill in `${VAR}`.
- **Fix**: Start from `doctl apps spec get APP_ID`, which carries the encrypted values, and change that.

## Key files
- `server/src/config.rs`: settings, and what the server reports about them
- `server/src/database.rs`: connection and sign-in
- `server/src/router.rs`: routes, `/health` and `/ready`
- `.do/app.yaml`: app spec. `app-settings.yml` merges it into the live spec on a push to `master`, if `DIGITALOCEAN_ACCESS_TOKEN` is set.
- `Dockerfile`, `scripts/test_image.sh`: the image, and the test CI runs on it
