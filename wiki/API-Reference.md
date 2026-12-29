# API Reference

This document lists the consumer-facing HTTP endpoints exposed by this service.

## Base URL

- Production: `https://<your-domain>`

## Health & Feeds

### `GET /health`

Returns basic service status (used by DigitalOcean health checks).

```bash
curl -sS https://<your-domain>/health | jq
```

### `GET /feed/rss.xml` and `GET /feed/feed.xml`

Return the RSS 2.0 and Atom 1.0 feeds. `/rss` and `/rss.xml` also serve the RSS feed.

```bash
curl -sS https://<your-domain>/feed/rss.xml
```

### `GET /sitemap.xml`

Returns the sitemap.

```bash
curl -sS https://<your-domain>/sitemap.xml
```

### `GET /post/<slug>/raw.md`

Returns the Markdown source of a published post.

### `GET /random`

Redirects to a random published post, or to `/archive` when there is none.

## API (server functions)

These endpoints are implemented via Leptos server functions. By default they use:

- `POST` requests with URL-encoded inputs (`application/x-www-form-urlencoded`)
- `JSON` responses (`application/json`)

### `POST /api/posts`

Fetch published posts, optionally filtered by tag.

- Inputs: `tags` (repeatable; optional)

```bash
# All posts
curl -sS -X POST https://<your-domain>/api/posts

# Filter by tags
curl -sS -X POST \
  -H 'content-type: application/x-www-form-urlencoded' \
  --data-urlencode 'tags=rust' \
  --data-urlencode 'tags=web-dev' \
  https://<your-domain>/api/posts
```

### `GET /api/post_cards`

Fetch every published post, newest first, without its text. The home page and the
archive use this.

```bash
curl -sS https://<your-domain>/api/post_cards
```

### `POST /api/tags`

Fetch the tags of published posts, with counts.

```bash
curl -sS -X POST https://<your-domain>/api/tags
```

### `POST /api/post`

Fetch a single published post by slug.

- Inputs: `slug` (required)

```bash
curl -sS -X POST \
  -H 'content-type: application/x-www-form-urlencoded' \
  --data-urlencode 'slug=my-post-slug' \
  https://<your-domain>/api/post
```

### `POST /api/increment_views`

Increment view counter for a post.

- Inputs: `id` (required; post record id suffix)

```bash
curl -sS -X POST \
  -H 'content-type: application/x-www-form-urlencoded' \
  --data-urlencode 'id=post-id' \
  https://<your-domain>/api/increment_views
```

### `POST /api/references`

Fetch published references.

```bash
curl -sS -X POST https://<your-domain>/api/references
```

### `POST /api/contact`

Send a contact message (requires SMTP env vars on the server).

- Inputs: `data[name]`, `data[email]`, `data[subject]`, `data[message]`
- An unacceptable field is answered with an error that names it.
- A browser that asks for `text/html` is redirected to `/contact?sent=true`.

```bash
curl -sS -X POST \
  -H 'content-type: application/x-www-form-urlencoded' \
  --data-urlencode 'data[name]=Jane Doe' \
  --data-urlencode 'data[email]=jane@example.com' \
  --data-urlencode 'data[subject]=Hello' \
  --data-urlencode 'data[message]=Hi there!' \
  https://<your-domain>/api/contact
```

### `GET /api/activities?page=<n>`

Fetch activities (paginated; 0-indexed).

```bash
curl -sS 'https://<your-domain>/api/activities?page=0'
```

### `GET /api/project_activities`

Fetch the three newest activities of each published project, keyed by the
project's `url`. An activity belongs to a project when its `source` is inside
the same GitHub repository. Projects without activity are left out.

### `POST /api/activities/create`

Create an activity.

- Inputs: `api_key` (required; must equal the server's `ACTIVITY_API_KEY`), `activity[content]`, `activity[tags][<n>]`, `activity[source]`

```bash
curl -sS -X POST \
  -H 'content-type: application/x-www-form-urlencoded' \
  --data-urlencode "api_key=$ACTIVITY_API_KEY" \
  --data-urlencode 'activity[content]=Shipped a new post' \
  --data-urlencode 'activity[tags][0]=rust' \
  https://<your-domain>/api/activities/create
```

## Deprecated (redirected)

The following older endpoints are retained as redirects to the `/api/*` equivalents:

- `/posts`, `/tags`, `/post`, `/increment_views`, `/contact`, `/references`
