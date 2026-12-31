---
name: coxeterelement-brand
description: Use when adding or changing any page, component, style or interface text on this blog, or when making an image or document that should look like it
---

# Coxeterelement Brand

The site is a parts catalog: a colored cover around plain, dense pages where things
are easy to find. The full reasoning is in `docs/design-decisions.md`. Tokens and
classes are in `style/tailwind.css`. Read the class list there before adding one.

## Colors

```css
/*                 light    dark */
--color-cover:     #4b655a  #26352f   /* around the page */
--color-cover-2:   #3b5148  #1c2823   /* tabs of other pages */
--color-cover-ink: #ffffff  #b5cfc2
--color-page:      #fbfcfb  #141a18
--color-page-2:    #eef1ef  #1e2623   /* notices, quotes */
--color-line:      #c8d0cb  #3e4a45   /* picture frames, row lines */
--color-ink:       #1f2925  #dfe6e2
--color-ink-2:     #56635d  #a0aca6   /* dates, summaries */
--color-link:      #3c6655  #a9cbbb
--color-mark:      #94661a  #d8b36d   /* the marked point of a figure */
--color-key:       #d6b47c  #d6b47c   /* buttons */
```

Use tokens, never hex values, in components. Write a new token as one
`light-dark()` pair. New text and background pairs need 4.5:1 in both themes.

## Type

- Archivo 800 at `font-stretch: 62%`: `h1`, `h2` and the name. Nothing else.
- Atkinson Hyperlegible Next: all other text, buttons and tabs included.
- Atkinson Hyperlegible Mono: code only.
- Fonts live in `public/fonts/`. The security policy blocks remote fonts.

## Layout

- The header and footer sit on the cover. Pages render inside `main.sheet`.
  Most start with `page_head::component` (`components/page_head.rs`), which also
  sets the description. Each page sets its own `Title`.
- `columns` with a `rail` for a side list, `department` for a group on the home
  page, `tiles` of `tile` for pictures, `row` for a post, `entry` for a dated
  item, `prose` for long text, `key` for a button.
- Pictures are root system figures from `components/figure.rs`. The large E8 that
  turns belongs to the home page.
- Check every page with no posts, one post and many.

## Do Not

- Add soft shadows, gradients, cards, or a hard edge under something that cannot
  be pressed.
- Use all-caps labels, middle dots, arrows, or one accented word in a heading.
- Use pipes, except between the page name and the site name in a document title.
- Move anything before someone presses something.
- Make a page that needs JavaScript to be read or a form that needs it to be sent.

## Words

Sentence case, plain verbs, first person for Alex. Buttons say what they do:
"Send message", "Load older notes". Errors say what happened and what to do next.
Dates are written out: "April 29, 2026".

## Check

```bash
make lint-tokens
```

Then look at the page in light and dark, at 390 and 1280 pixels wide, with the
keyboard, and with JavaScript off.
