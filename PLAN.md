# Roadmap

This document outlines planned features and technical improvements for the blog engine.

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

## Q1 2026: Reader Experience

This quarter improves the core reading experience.

-   **Full-text search**: The search in the header covers titles, summaries and topics. Searching the text of posts needs an index in SurrealDB.

## Q2 2026: Community Features

This quarter adds features for reader interaction.

-   **Comments**: A self-hosted commenting system will be added to allow for discussions on posts. The implementation will focus on privacy and performance, avoiding third-party tracking. It will be built directly within the existing Rust and SurrealDB stack.
-   **Social Sharing**: Implement lightweight social sharing links that use direct URLs rather than third-party JavaScript widgets. This will allow readers to share content easily without sacrificing page load performance or privacy.
-   **Newsletter Signup**: Add a newsletter signup form, likely integrated with a self-hosted or privacy-focused email provider. The focus will be on a non-intrusive design.

## Backlog

These items are under consideration for future quarters.

-   **JSON Feed**: Publish `/feed/feed.json` next to the Atom and RSS feeds.
-   **Archive Pagination**: `/archive` renders every post in one pass. Page it once the list grows past about 200 posts.
-   **Admin Interface**: A simple, secure web interface for creating, editing, and managing posts. This would reduce the need to interact directly with the database or filesystem for content management.
-   **Offline Reading**: Implement basic Progressive Web App (PWA) functionality to allow articles to be read offline. This would improve the experience for readers with intermittent connectivity.
-   **AI-Powered Suggestions**: Experiment with using local, privacy-preserving AI models to suggest tags or generate summaries for new posts. This is a low-priority exploration, contingent on the maturity and performance of local AI models.
