# Design Decisions: 0.2.0 Redesign

Why the site looks the way it does, and the rules for keeping it that way. The
values live in the `@theme` block of
[`style/tailwind.css`](../style/tailwind.css).

## The Idea

The site is called *coxeterelement*. A Coxeter element is the product of every
mirror in a kaleidoscope. Applied to a root system seen from the right
direction, it turns the whole picture by one step, so one wedge, repeated, draws
all of it.

That is the site's one ornament, and everything else stays quiet around it:

- The home page shows E8: 240 points, 6,720 lines, 30 wedges. The wedges fan out
  from one when the page loads. Nothing else on the site moves by itself.
- Each post gets a smaller figure (D5 to D8, E6 or E7), chosen by its slug.
- The 404 page shows E6 with a wedge missing.

[`app/src/components/figure.rs`](../app/src/components/figure.rs) computes them.
It draws one wedge and repeats it with SVG `<use>`, which keeps E8 under 15 KB.
Its tests check the number of roots and lines against the known values.

The figures are chalk on a board, so every page opens with a chalkboard band that
holds the header and title. The board is the same in both themes.

## Color

| Token | Light | Dark | Use |
|-------|-------|------|-----|
| `board` | `#14382f` | same | The band at the top of every page |
| `chalk` | `#f0f5ec` | same | Text on the board |
| `dust` | `#a9c2b4` | same | Secondary text and figure lines on the board |
| `yellow` | `#f6d155` | same | Points, links and focus on the board |
| `paper` | `#eef3f0` | `#0c241e` | Page background |
| `paper-2` | `#dde7e1` | `#14382f` | Quotes, fields, notices, footer |
| `ink` | `#10261f` | `#e6efe7` | Text |
| `ink-2` | `#486056` | `#a3bbae` | Dates, summaries, captions |
| `link` | `#2143b8` | `#a9c1ff` | Links and focus |
| `code` | `#0f2c25` | `#081914` | Code blocks |

Text needs a contrast of at least 4.5:1. Current ratios:

| Text | On | Light | Dark |
|------|----|-------|------|
| `chalk` | `board` | 11.5 | 11.5 |
| `dust` | `board` | 6.7 | 6.7 |
| `yellow` | `board` | 8.6 | 8.6 |
| `ink` | `paper` | 14.1 | 13.8 |
| `ink-2` | `paper` | 6.0 | 7.9 |
| `link` | `paper` | 7.3 | 9.1 |
| `ink` | `paper-2` | 12.5 | 10.9 |
| `ink-2` | `paper-2` | 5.3 | 6.2 |
| `link` | `paper-2` | 6.4 | 7.1 |

## Type

- **Familjen Grotesk** for headings and interface text. It has enough character
  at large sizes to carry a page alone.
- **STIX Two Text** for reading. It was drawn for scientific publishing and sits
  well next to the KaTeX formulas in posts.
- **Spline Sans Mono** for code, and only code.

The fonts are served from `public/fonts/` with their licenses. The security
policy only allows fonts from this site, so a font from Google Fonts will not
load, and nothing on the page will say so.

## Rules

- Everything is left-aligned. Text columns stay under about 75 characters.
- Separate things with space. No hairline rules between list items, no cards, no
  rounded corners, no shadows, no gradients.
- Sentence case everywhere. No all-caps labels, middle dots, pipes or arrows.
- Links are underlined. On the board they are yellow, elsewhere blue.
- Dates are written out, as in "April 29, 2026". The API returns ISO timestamps
  and `components/date.rs` formats them.
- Messages say what happened and what to do next. An empty list and a failed
  request are different messages.
- Colors come from tokens. `make lint-tokens` rejects `bg-[#hex]` in components.
- Links to feeds and `raw.md` need `rel="external"`, or the router treats them as
  pages and shows a 404.
- Addresses of posts, `/contact` and `/references` must not change. `/activity`
  redirects to `/notes`.
- Raw Markdown is at `/post/:slug/raw.md` because Axum 0.8 does not allow a
  literal suffix after a path parameter in the same segment.

`.claude/skills/coxeterelement-brand/SKILL.md` gives coding agents a short
version of this page.

## Alternatives Considered

- **Dual-Mode Editorial Engineer**, the first version on this branch: a display
  serif in italics, burgundy accents, hairline rules and small tracked capitals.
  It was replaced because it looked like many other generated editorial themes,
  and nothing in it belonged to this site in particular.
- **A raster image or canvas for the figure.** SVG stays sharp, takes its colors
  from the stylesheet, and is there before any script runs.
- **A dark-only site.** The board works on both grounds, and long posts are easier
  to read on a light one for many people.
