# Workflows

| File | Runs on | What it checks |
|------|---------|----------------|
| `rust.yml` | Pull requests and `master`, when code, migrations, styles or static files change | Formatting, clippy, every test in debug and release mode, coverage, WASM size |
| `docker-build-test.yml` | Pull requests and `master`, when something in the image changes | Lints and scans the Dockerfile, builds the image, runs it as App Platform does and opens it in a browser |
| `ci-docker-pr.yml` | Pull requests that change the Dockerfile or a `Cargo.toml` | In seconds: that the Dockerfile copies every crate and installs what the build needs |
| `migrations.yml` | Pull requests and `master`, when migrations change | Syntax of `migrations/*.surql`, and the migration tests |
| `secrets-scan.yml` | Every pull request, `master`, weekly | gitleaks over the whole history |
| `audit.yml` | Changes to `Cargo.lock`, weekly | `cargo audit` |
| `pr-size-check.yml` | Pull requests | Comments when one has 2000 lines or more |
| `claude.yml`, `claude-code-review.yml` | Mentions, and pull requests by other people | Claude's answers and reviews |

**None of these stops a deployment.** DigitalOcean deploys every push to
`master` by itself. To keep failing code off `master`, require these checks in
the repository settings.

GitHub turns off a scheduled workflow after 60 days without activity in the
repository, and then its other triggers stop too. Turn it back on under
**Actions**.

`actions/setup-rust` and `actions/install-surrealdb` hold the steps several jobs
share. Third-party actions are pinned to a commit, with the version in a comment.

## When the image test fails

Run it locally:

```bash
docker build -t blog .
scripts/test_image.sh blog
```

It prints the logs of the site and the database when it fails.
