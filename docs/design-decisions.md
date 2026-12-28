# Design Decisions: 0.2.0 Redesign

A record of the design direction chosen for the alexthola.com redesign, the
alternatives weighed, and why. The token values themselves live in the `@theme`
block of [`style/tailwind.css`](../style/tailwind.css).

## Context

The redesign targeted four qualities: slick, simple, modern, elegant. Three
principles came out of studying other sites and became the floor for any
direction:

1. **Off-white ground, never pure white** (`#ecedef` here).
2. **One accent color** reused for hover, current-state, rules, and underlines.
3. **Typographic role-splits**: display ≠ body ≠ meta, with mono carrying
   metadata weight instead of icons.

## Decision

**Direction D: Dual-Mode Editorial Engineer.** A light-first design with
full dark-mode parity from day one, built from these moves:

- **Type**: display serif for H1–H2, sans body (variable, ~470 weight), mono for
  meta and code: the editorial-engineer pairing.
- **Accent**: burgundy `#7a2942`, warm enough to carry editorial weight and a
  clean break from the old `#ffef5c` yellow.
- **Color modes**: light and dark both designed first-class, tokens declared in
  the Tailwind v4 `@theme` block, accent contrast verified at ≥4.5:1 in both.
- **Distinctive moves (non-negotiable)**: italic-accented nameplate, date-stamp
  post-list tiles, accent-underline prose links, and the `↗` outbound glyph.
  Without these, the design reads as a generic template.

Supporting decisions:

| Decision | Resolution |
|----------|-----------|
| Accent color | Burgundy `#7a2942` (light) / `#c47c80` (dark, 5.7:1 AA) |
| Body type | Hybrid: serif headings, sans body, mono meta/code |
| `/activity` route | Promoted to a top-level `/notes` microblog |
| Header chrome | Unfixed: scrolls with the page so the reading column breathes |
| Newsletter | Slot designed, integration deferred |

## Usage Rules

- Components use token utilities (`bg-paper`, `text-accent`, `border-rule`),
  never `bg-[#hex]`. `make lint-tokens` enforces this. Add a token only when no
  existing one has the role.
- Text needs 4.5:1 contrast against `--color-paper`. Current ratios:

  | Token | Light | Dark | Use |
  |-------|-------|------|-----|
  | `ink` | 16.9 | 15.6 | Primary text |
  | `ink-2` | 12.3 | 10.1 | Secondary text |
  | `ink-3` | 5.6 | 5.5 | Muted text, mono kickers |
  | `ink-4` | 2.8 | 2.8 | Fails AA: separators and other decoration only |
  | `accent` | 8.1 | 5.7 | Links, hover, current state |

- Body text uses `"wght" 470`, a deliberate step between regular and medium.
- Post permalinks (`/post/:slug`), `/contact` and `/references` must not change.
  `/activity` redirects to `/notes` with a 301.
- Raw markdown is served at `/post/:slug/raw.md` because Axum 0.8 does not allow
  a literal suffix after a path parameter in the same segment.

## Alternatives Considered

The four directions were scored across eleven criteria. Direction D scored
highest on the four target adjectives and was the only one to land all four
without compromise.

- **A: Quiet Editorial** (serif-led, light-only V1). Strong on
  simple and elegant, weak on modern. Light-only would have left the dark-mode
  backlog half-done, and a serif body fights Rust code snippets.
- **B: Warm Engineer** (single variable sans, keeps yellow).
  Closest to the existing identity and lowest migration shock, but weakest on
  elegant. Without distinctive moves it reads as "another competent Tailwind
  blog."
- **C: Indieweb Maximal** (text-first, no sans face). Strongest on simple and
  elegant but weakest on modern: lacking a sans face, dark mode, and a newsletter
  slot made it the hardest to evolve, and it read as deliberately retro for a
  consulting brand.

## Consequences

Direction D carries the highest implementation cost of the four (two color
modes, three font families, and a token system take more iterations), but the
marginal effort over the alternatives is small and the token system pays back on
every future feature. The accepted trade-offs and their mitigations:

- **Higher token discipline** → a lint rule fails the build on arbitrary
  `bg-[#hex]` values in components.
- **Three webfont families (~200KB)** → one Google Fonts stylesheet
  with `display=swap`. (The previous site shipped ~600KB across 28 Poppins files, so
  this is a net reduction.)
- **Two color modes designed up front** → both accent variants and their contrast
  ratios were computed before any component was touched.

The redesign was scoped tightly: theme-toggle UI polish, newsletter integration,
JSON Feed, comments, and a syntax-highlighting overhaul were all explicitly
deferred.
