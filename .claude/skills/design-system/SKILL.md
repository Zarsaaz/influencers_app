---
name: design-system
description: Visual rules for every page of the web app (apps/web): solid colour tokens, fonts, boxes, stickers, buttons, motion, copy and accessibility. Use before creating or changing any UI, page, component, animation or copy in apps/web, together with the impeccable skill, so the whole product stays one system.
---

# DealPakki design system

Direction: **solid, loud, desi Gen Z, neo-brutal.**
- Flat solid fills only: no gradients, glows, blur, grain or glass.
- Huge bold type, and everything lives in boxes with hard offset shadows.
- Slightly tilted stickers.
- One signature motion moment: the creator swipe deck.
- Dark-first, with a light mode that uses cream, 2px ink borders and ink shadows.

The live reference is `/design` (`apps/web/src/app/design/page.tsx`). It computes contrast ratios from the real token values. If you add a colour pair, add it to `PAIRS` there.

For critique, polish, audit or new screens, also use the vendored **impeccable** skill (`.claude/skills/impeccable`). Read its `reference/craft-floor.md` before any UI edit. After UI changes, run its detector from `apps/web`:

```bash
../../.claude/skills/impeccable/scripts/impeccable detect --json --changed
```

## Folder map (`apps/web/src`)

| Folder | What goes there |
|---|---|
| `app/` | Routes only: `layout.tsx`, `page.tsx`, `design/`, and later `(app)/…` |
| `components/ui/` | Primitives: `box.tsx`, `button.ts`, `sticker.tsx`, `motion.tsx`, `confetti.tsx` |
| `components/layout/` | `site-nav.tsx`, `site-footer.tsx`, `wordmark.tsx` |
| `components/providers.tsx` | Theme + language + MotionConfig |
| `features/<feature>/` | Feature sections and their logic, e.g. `landing/`, `waitlist/` |
| `i18n/copy.ts` | Every user-facing string, `en` and `ur` (Roman Urdu) |
| `lib/` | Framework-free helpers: `cn`, `fonts`, `site` config, `contrast` |

## Tokens (`app/globals.css`)

Use the Tailwind classes generated from the tokens. Never put raw hex in components.

| Token | Class | Use |
|---|---|---|
| bg / surface / surface-2 / line | `bg-bg`, `bg-surface`, `bg-surface-2`, `border-line` | Page, boxes, inner wells, borders (theme-aware) |
| fg / muted | `text-fg`, `text-muted` | Body text, secondary text |
| accent-text | `text-accent-text` | Accent word (volt on dark, violet on light) |
| danger | `text-danger`, `border-danger` | Errors (AA in both themes) |
| volt, pink, lilac, chai, cream | `bg-volt` … | Solid bright fills. **Always ink text on them.** |
| grape | `bg-grape` | Large panels with cream text (7:1) |
| violet | `bg-violet` | Big shapes only. 3.8:1 with cream, so never small text |
| pop-shadow | `shadow-[3px_3px_0_0_var(--pop-shadow)]` | Sticker/chip hard shadow (cream on dark, ink on light) |

Theme variants: `dark:` and `light:` key off `data-theme` on `<html>`, which is set from the `theme` cookie.

## Type

- **Display:** `font-display font-extrabold tracking-[-0.04em]` (Bricolage Grotesque).
  - Tracking floor is −0.04em.
  - Display max is 6rem; the decorative footer wordmark is the only exception.
- **Accent:** `font-serif italic font-normal text-accent-text` (Instrument Serif). One or two words per headline, max.
- **Body:** Geist (default), 16–18px, `leading-relaxed`, measure ≤ 65ch.
- **Mono:** Geist Mono, **only for numbers and data** (prices, timers, stats, Spark counts). Never for labels.
- Fonts are self-hosted from npm via `next/font` (`lib/fonts.ts`). No font or icon CDNs.

## Building blocks

- `Box` (`components/ui/box.tsx`): the solid surface. `interactive` adds a hover lift and the accent hard shadow (`accent="var(--pink)"`).
- `buttonClasses(variant, size)` (`ui/button.ts`): for `<button>`, `<a>` and `<Link>` alike. Variants: volt (primary), pink, outline, ghost.
- `Sticker` (`ui/sticker.tsx`): tilted label. Pass a lucide icon via `icon`.
- `SectionHeading` (`features/landing/section-heading.tsx`): title + sub. **No eyebrow or kicker label above headings, ever.**
- `CountUp` and `RollingNumber` (`ui/motion.tsx`) render through MotionValues. `Confetti` is reserved for a deal being sent.

## Hard rules

- No gradients, radial glows, blur/backdrop-filter, grain or glassmorphism.
- No eyebrow or kicker labels above headings.
- Icons only from `lucide-react`. No emoji or unicode glyphs (✓ ✦ 🇵🇰 💸) as icons or decoration.
- No grid of same-size icon + heading + text cards as page structure. Group sequential content in one panel, as in `how-it-works.tsx`.
- No hidden-until-scrolled entrance animations. Content is visible before JS runs.

## Motion

- `motion/react`. Exponential ease-out (`[0.16, 1, 0.3, 1]`), ≤ 0.5s. Springs only for layout and toggles.
- Signature moment: the swipe deck (drag, stamps, confetti). Everything else is quiet feedback: hover lift, tab pill, toggle, accordion, rotating word, marquee.
- Respect reduced motion: `MotionConfig reducedMotion="user"`, CSS loops off in the `prefers-reduced-motion` block, and intervals only while in view.

## Copy

- All strings live in `i18n/copy.ts`, with `en` (default) and `ur` (Roman Urdu). Read them with `useCopy()`. The choice is saved in the `lang` cookie.
- Tone: friendly, short, a little cheeky. Mix English nouns naturally in Roman Urdu.
- **No em dashes (—) anywhere on the site.** Use a full stop, comma, colon or "and". `pnpm lint` fails on them (`lint:copy`).

## Accessibility (every change)

- Text pairs ≥ 4.5:1 (check `/design`), with ink on every bright fill.
- Use real `<button>` and `<a>` elements, `aria-*` for switches, tabs and radios, and the visible `--focus` ring.
- Decorative art gets `aria-hidden`.
- Works at 360px with no horizontal scroll. Tap targets ≥ 40px.

## Verify visually

Screenshot desktop (1440×900) and phone (iPhone 14), in both themes and both languages, before calling UI work done.
