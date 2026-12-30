---
name: coxeterelement-brand
description: Use when adding or changing any page, component, style or interface text on this blog, or when making an image or document that should look like it
---

# Coxeterelement Brand

The site is a parts catalog: a loud cover around plain, dense pages where things
are easy to find. The full reasoning is in `docs/design-decisions.md`. Tokens and
classes are in `style/tailwind.css`. Read the class list there before adding one.

## Colors

```css
/*                 light    dark */
--color-cover:     #00694c  #0a3f30   /* around the page */
--color-cover-2:   #004e38  #072c22   /* tabs of other pages */
--color-cover-ink: #ffffff  #8ff0c4
--color-page:      #ffffff  #0a1613
--color-page-2:    #edf3ef  #13261f   /* notices, quotes */
--color-line:      #bfccc5  #365347   /* picture frames, row lines */
--color-ink:       #10201a  #e8f3ee
--color-ink-2:     #4c5f56  #a0b8ad   /* dates, summaries */
--color-link:      #00744f  #8ff0c4
--color-mark:      #d4500a  #ff9447   /* the marked point of a figure */
--color-key:       #ff9447  #ff9447   /* buttons */
```

Use tokens, never hex values, in components. Write a new token as one
`light-dark()` pair. New text and background pairs need 4.5:1 in both themes.

## Type

- Archivo 800 at `font-stretch: 62%`: `h1`, `h2` and the name. Nothing else.
- Atkinson Hyperlegible Next: all other text, buttons and tabs included.
- Atkinson Hyperlegible Mono: code only.
- Fonts live in `public/fonts/`. The security policy blocks remote fonts.

## Layout

- The header and footer sit on the cover. Pages render inside `main.sheet` and
  start with `PageHead` (`components/page_head.rs`), which also sets the title
  and description.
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
