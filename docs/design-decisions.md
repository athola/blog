# Design Decisions: 0.2.0 Redesign

Why the site looks the way it does, and the rules for keeping it that way. The
values live in the `@theme` block of
[`style/tailwind.css`](../style/tailwind.css).

## The Idea

The site is a parts catalog. A printed catalog has a loud cover so you can find
it on the shelf, and plain, dense pages so you can find things inside it. This
site works the same way:

- The yellow cover holds the name, search, and tabs. The white page sits inside.
- The home page is the catalog itself: departments with a picture for every item,
  and an index at the side that opens in place.
- [`/archive`](../app/src/archive.rs) is one long list. Nothing is paged.

Four sites shaped it. [McMaster-Carr](https://www.mcmaster.com) gave the order of
things and the yellow book. [RockAuto](https://www.rockauto.com) gave the index
with a box in front of everything that opens. PostHog gave the buttons that sink
when pressed, and one thing to play with. A Hacker News
[thread](https://news.ycombinator.com/item?id=47302553) was a reminder that
people like pages that load at once and show everything.

The name *coxeterelement* gives the pictures. A Coxeter element is the product of
every mirror in a kaleidoscope. Applied to a root system seen from the right
direction, it turns the whole picture by one step. Each figure has one marked
point with its lines. On the home page a button turns E8 by that step, and after
30 presses the point is back where it started. Each post gets a figure chosen by
its slug, and the 404 page shows one with a piece missing.

The figures are files in `public/figures/`.
[`figure/drawing.rs`](../app/src/components/figure/drawing.rs) draws them, and
its tests check the number of roots and lines against the known values and fail
if a file is out of date. To write them again:

```bash
UPDATE_FIGURES=1 cargo test -p app figure
```

## Color

| Token | Light | Dark | Use |
|-------|-------|------|-----|
| `cover` | `#ffc91f` | `#1d2f8f` | Around the page |
| `cover-2` | `#e3a500` | `#14216a` | Tabs of the other pages |
| `cover-ink` | `#14171f` | `#ffd94f` | Text on the cover |
| `page` | `#ffffff` | `#0f1430` | The page |
| `page-2` | `#eef0f4` | `#1a2145` | Notices, quotes, the turntable |
| `line` | `#c3c8d2` | `#3b4577` | Frames of pictures, lines between rows |
| `ink` | `#14171f` | `#edf0fb` | Text |
| `ink-2` | `#535a68` | `#a9b1d3` | Dates, summaries, captions |
| `link` | `#1b3fd6` | `#ffd94f` | Links, focus, the marked point |
| `key` | `#ffc91f` | same | Buttons |
| `key-edge` | `#14171f` | `#a87a00` | The side of a button |
| `code` | `#14171f` | same | Code blocks |

Text needs a contrast of at least 4.5:1. Current ratios:

| Text | On | Light | Dark |
|------|----|-------|------|
| `cover-ink` | `cover` | 11.6 | 8.2 |
| `cover-ink` | `cover-2` | 8.2 | 10.5 |
| `ink` | `page` | 17.9 | 15.9 |
| `ink-2` | `page` | 6.9 | 8.5 |
| `link` | `page` | 7.7 | 13.1 |
| `ink` | `page-2` | 15.7 | 13.7 |
| `ink-2` | `page-2` | 6.1 | 7.4 |
| `link` | `page-2` | 6.7 | 11.3 |

Both values of a color sit in one `light-dark()`. The theme switch only sets
`color-scheme`, so the site follows the system until someone presses it.

## Type

- **Archivo**, weight 800 at its narrowest width, for the name and headings. It
  is loud in little room, like a department heading in a catalog.
- **Atkinson Hyperlegible Next** for everything else. The Braille Institute drew
  it so that similar letters are hard to confuse, which suits part names and
  dense lists.
- **Atkinson Hyperlegible Mono** for code, and only code.

The fonts are served from `public/fonts/` with their licenses. The security
policy only allows fonts from this site, so a font from Google Fonts will not
load, and nothing on the page will say so.

## Rules

- Everything is left-aligned. Long text stays under about 75 characters a line.
- A thick rule opens a department. A thin one separates rows of a list. Neither
  is used for anything else.
- Only things you can press have a hard edge under them. No soft shadows, no
  gradients, no cards.
- Nothing moves until someone presses something.
- Every page must look finished with no posts at all.
- Every page must work without JavaScript, contact form and search included.
- Sentence case everywhere. No all-caps labels, middle dots, pipes or arrows.
  Document titles are the exception: they join page and site name with a pipe.
- Links in text are underlined. In navigation and lists the place says enough.
- Dates are written out, as in "April 29, 2026". The API returns ISO timestamps
  and `components/date.rs` formats them.
- Messages say what happened and what to do next. An empty list and a failed
  request are different messages, and a failed one answers with status 503.
- Colors come from tokens. `make lint-tokens` rejects `bg-[#hex]` in components.
- Links to feeds and `raw.md` need `rel="external"`, or the router treats them as
  pages and shows a 404.
- Addresses of posts, `/contact` and `/references` must not change. `/activity`
  redirects to `/notes`. The database makes the address of a new post from its
  title, and keeps it when the title changes.
- Raw Markdown is at `/post/:slug/raw.md` because Axum 0.8 does not allow a
  literal suffix after a path parameter in the same segment.

`.claude/skills/coxeterelement-brand/SKILL.md` gives coding agents a short
version of this page.

## Alternatives Considered

- **Dual-Mode Editorial Engineer**, the first version on this branch: a display
  serif in italics, burgundy accents, hairline rules and small tracked capitals.
  It looked like many other generated editorial themes.
- **The chalkboard**, the second version: a dark green band with chalk figures
  over a serif text column. It belonged to the name, but it was a picture above
  an ordinary blog. It did not help anyone find a post.
- **Drawing the figures in the page.** It worked for one figure. A catalog shows
  dozens, so they became files that the browser loads once.
- **Pages of ten posts.** A list of titles is small, and one page can be searched
  with the browser.
