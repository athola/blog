# Roadmap

What is planned for the blog engine.

## Site Redesign 0.2.0 (`site-redesign-0.2.0`)

The rationale and usage rules are in
[`docs/design-decisions.md`](./docs/design-decisions.md).

- Every page redesigned as a parts catalog with root system figures, self-hosted
  fonts, light and dark themes, and a switch between them.
- Search over titles, summaries and topics from the header.
- New routes: `/archive`, `/about`, `/colophon`, and `/notes` (formerly
  `/activity`, which redirects).
- GitHub and X activity synced into `/notes` and `/references`.
- Server-side: `/random`, `/post/:slug/raw.md`, an Atom feed at
  `/feed/feed.xml`, and an RSS alias at `/feed/rss.xml`.
- Post pages: canonical and Markdown `<link>` elements, Schema.org data, a table
  of contents, and a real 404 for posts that don't exist.

## Next

-   **Full-text search**: The search in the header covers titles, summaries and topics. Searching the text of posts needs an index in SurrealDB.
-   **Comments**: Hosted on this site, without third-party tracking. The tables exist in `migrations/0003_add_comments.surql`; no page uses them yet.
-   **Sharing links**: Plain links, without widgets from other sites.
-   **Newsletter signup**: A form for new-post mails.

## Backlog

Ideas without an order.

-   **JSON Feed**: Publish `/feed/feed.json` next to the Atom and RSS feeds.
-   **Archive Pagination**: `/archive` renders every post in one pass. Page it once the list grows past about 200 posts.
-   **Admin Interface**: A page for writing and editing posts, instead of queries against the database.
-   **Offline Reading**: Keep opened posts readable without a connection (PWA).
-   **Suggested tags and summaries**: Try a local model for new posts. Low priority.
