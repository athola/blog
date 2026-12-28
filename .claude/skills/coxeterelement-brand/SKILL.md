---
name: coxeterelement-brand
description: Use when adding or changing any page, component, style or interface text on this blog, or when making an image or document that should look like it
---

# Coxeterelement Brand

The full reasoning is in `docs/design-decisions.md`. Tokens and classes are in
`style/tailwind.css`. Read the class list there before adding a class.

## Colors

```css
/* the board, same in both themes */
--color-board: #14382f;  --color-chalk: #f0f5ec;
--color-dust: #a9c2b4;   --color-yellow: #f6d155;
/* light                    dark */
--color-paper: #eef3f0;  /* #0c241e */
--color-paper-2: #dde7e1;/* #14382f */
--color-ink: #10261f;    /* #e6efe7 */
--color-ink-2: #486056;  /* #a3bbae */
--color-link: #2143b8;   /* #a9c1ff */
--color-code: #0f2c25;   /* #081914 */
```

Use tokens, never hex values, in components. Yellow belongs to the board only.
New text and background pairs need 4.5:1 in both themes.

## Type

- Familjen Grotesk 700: headings. 400 to 600: navigation, dates, labels, buttons
  (class `ui`).
- STIX Two Text 400, 1.1875rem, line height 1.6: everything people read.
- Spline Sans Mono: code only.
- Fonts live in `public/fonts/`. The security policy blocks remote fonts.

## Layout

- Every page starts with a `board page-head` section holding the `h1`
  (`components/page_head.rs`), then a `wrap page` container.
- Left-aligned, 80rem at most, text columns 40 to 42rem.
- Lists use `entry`: date on the left, content on the right, stacked below 48rem.
- Long text goes in `prose`.
- Figures come from `components/figure.rs`: at most one per page, always on the
  board, E8 only on the home page.

## Do Not

- Add cards, shadows, gradients, rounded corners, or rules between list items.
- Use all-caps labels, middle dots, pipes, arrows, or one accented word in a
  heading.
- Animate anything on load except the home page figure.
- Put a figure or a pattern behind text.

## Words

Sentence case, plain verbs, first person for Alex. Buttons say what they do:
"Send message", "Load older notes". Errors say what happened and what to do next.
Dates are written out: "April 29, 2026".

## Check

```bash
make lint-tokens
```

Then look at the page in light and dark, at 390 and 1280 pixels wide, with the
keyboard, and with reduced motion on.
