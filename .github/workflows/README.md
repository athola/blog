# Workflows

| File | Runs on | What it checks |
|------|---------|----------------|
| `rust.yml` | Pull requests and `master`, when code, migrations, styles or static files change | Formatting, clippy, every test in debug mode and most in release mode, coverage, WASM size |
| `docker-build-test.yml` | Pull requests and `master`, when something in the image changes | Lints and scans the Dockerfile, builds the image, runs it as App Platform does and opens it in a browser |
| `ci-docker-pr.yml` | Pull requests that change the Dockerfile or a `Cargo.toml` | In seconds: that the Dockerfile copies every crate and installs what the build needs |
| `migrations.yml` | Pull requests and `master`, when migrations or their scripts change | Syntax of `migrations/*.surql`, an upgrade of a database with old rows, an update of the database server from 2.6.5, and the migration tests |
| `app-settings.yml` | `master`, when `.do/app.yaml` changes, or by hand | Nothing: it applies the settings to the live app, see `DEPLOYMENT.md` |
| `markdown.yml` | Pull requests and `master`, when Markdown changes | `make lint-md` |
| `secrets-scan.yml` | Every pull request, `master`, weekly | gitleaks over the whole history |
| `audit.yml` | Changes to `Cargo.lock`, weekly | `cargo audit` |
| `pr-size-check.yml` | Pull requests | Comments when one has 2000 lines or more |
| `claude.yml`, `claude-code-review.yml` | Mentions, and pull requests by other people | Claude's answers and reviews |

**None of these stops a deployment.** DigitalOcean deploys every push to
the branch in the live settings by itself, which `.do/app.yaml` sets to `master`. To keep failing code off `master`, require checks in the
repository settings. Most of these only run when certain files change, and a
required check that doesn't run blocks the pull request for good. So require only
the ones that always run, or take the `paths` filter out of the others first.

GitHub turns off a scheduled workflow after 60 days without activity in the
repository, and then its other triggers stop too. Turn it back on under
**Actions**.

`actions/setup-rust` and `actions/install-surrealdb` hold the steps several jobs
share. Third-party actions are pinned to a commit, with the version in a comment.
Dependabot opens one pull request a month to update them.

## When the image test fails

Run it locally:

```bash
docker build -t blog .
scripts/test_image.sh blog
```

It prints the logs of the site and the database when it fails.
