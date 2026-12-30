# API Reference

The HTTP endpoints of the site. `https://<your-domain>` stands for its address.

## Status codes

| Status | Meaning |
|--------|---------|
| 400 | Something in the request is not acceptable. The answer says what. |
| 403 | The API key is missing or wrong |
| 429 | Too many requests. `Retry-After` says how many seconds to wait. |
| 500 | The request could not be handled, for example because a query failed. The log has the reason. |
| 503 | The database is not connected yet, or a feed could not be read from it |

## Health & Feeds

### `GET /health`

Answers 200 while the server runs, even without a database.

```bash
curl -sS https://<your-domain>/health | jq
```

### `GET /ready`

Answers 200 once the database is connected, and 503 before that. App Platform
sends visitors to an instance only after this succeeds.

### `GET /feed/rss.xml` and `GET /feed/feed.xml`

Return the RSS 2.0 and Atom 1.0 feeds with the newest 50 posts. `/rss` and `/rss.xml` also serve the RSS feed.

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

- Inputs: `tags[0]`, `tags[1]` and so on (optional, at most 20). A post needs one of them.

```bash
# All posts
curl -sS -X POST https://<your-domain>/api/posts

# Filter by tags
curl -sS -X POST \
  -H 'content-type: application/x-www-form-urlencoded' \
  --data-urlencode 'tags[0]=rust' \
  --data-urlencode 'tags[1]=web-dev' \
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

Fetch a single published post by slug, with its text as HTML. The answer is
`null` if there is no such post.

- Inputs: `slug` (required)

```bash
curl -sS -X POST \
  -H 'content-type: application/x-www-form-urlencoded' \
  --data-urlencode 'slug=my-post-slug' \
  https://<your-domain>/api/post
```

### `POST /api/references`

Fetch published references.

```bash
curl -sS -X POST https://<your-domain>/api/references
```

### `POST /api/contact`

Send a contact message (requires SMTP env vars on the server).

- Inputs: `data[name]`, `data[email]`, `data[subject]`, `data[message]`
- An unacceptable field is answered with 400 and an error that names it.
- A browser that asks for `text/html` is sent back to `/contact`, with the result in the address.
- Each address may send 10 messages in 10 minutes.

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

Fetch activities, newest first, 10 at a time. The first page is 0. `origin` says
where a synced activity came from, and is `null` for one written here.

```bash
curl -sS 'https://<your-domain>/api/activities?page=0'
```

### `GET /api/project_activities`

Fetch the three newest activities of each published project, keyed by the
project's `url`. An activity belongs to a project when its `source` is inside
the same GitHub repository. Projects without activity are left out.

### `POST /api/activities/create`

Create an activity.

- Inputs: `api_key` (required; must equal the server's `ACTIVITY_API_KEY`, or the answer is 403), `activity[content]`, `activity[tags][<n>]`, `activity[source]`, `activity[created_at]` (such as `2026-12-30T12:00:00Z`; now, if left out)

```bash
curl -sS -X POST \
  -H 'content-type: application/x-www-form-urlencoded' \
  --data-urlencode "api_key=$ACTIVITY_API_KEY" \
  --data-urlencode 'activity[content]=Shipped a new post' \
  --data-urlencode 'activity[tags][0]=rust' \
  https://<your-domain>/api/activities/create
```

## Deprecated (redirected)

These older addresses redirect to the same name under `/api`:

- `/posts`, `/tags`, `/post`
- `/contact` and `/references`, except for GET, which shows the page
