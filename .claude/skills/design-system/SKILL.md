---
name: design-system
description: Visual rules for every page of the web app (apps/web) — colour tokens, fonts, boxes, stickers, buttons, motion and accessibility. Use before creating or changing any UI, page, component, animation or copy in apps/web, so the whole product looks like one system.
---

# DealPakki design system

Direction: **Loud, Real, Desi Gen Z.** Dark-first, huge bold type, everything lives in boxes, hard offset shadows, slightly tilted stickers, springy motion. Light mode is neo-brutal: cream background, 2px ink borders, ink hard shadows.

The live reference is `/design` (`apps/web/src/app/design/page.tsx`). It computes contrast ratios from the real token values — if you add a colour pair, add it to `PAIRS` there.

## Tokens (`apps/web/src/app/globals.css`)

Use Tailwind classes generated from the tokens — never raw hex in components.

| Token | Class | Use |
|---|---|---|
| bg / surface / surface-2 / line | `bg-bg`, `bg-surface`, `bg-surface-2`, `border-line` | Page, boxes, inner wells, borders (theme-aware) |
| fg / muted | `text-fg`, `text-muted` | Body text, secondary text |
| accent-text | `text-accent-text` | Accent words/labels (volt on dark, violet on light) |
| danger | `text-danger`, `border-danger` | Errors (passes AA in both themes) |
| volt, pink, lilac, chai | `bg-volt` … | Bright fills. **Always ink text on them.** |
| violet | `bg-violet` | Glows, gradients, big shapes only — 3.8:1 with cream, never small text |
| grape | `bg-grape` | Large panels with cream text (7:1) |
| ink, cream | `text-ink`, `bg-cream` | Constant in both themes |
| pop-shadow | `shadow-[3px_3px_0_0_var(--pop-shadow)]` | Sticker/chip hard shadow (cream on dark, ink on light) |

Theme variants: `dark:` and `light:` custom variants key off `data-theme` on `<html>` (set from the `theme` cookie in `layout.tsx`).

## Type

- Display: `font-display font-extrabold tracking-[-0.045em]` (Bricolage Grotesque). Headlines use `leading-[0.86–0.92]`.
- Accent: `font-serif italic font-normal text-accent-text` (Instrument Serif) — at most one or two words per headline. Never body copy.
- Body: Geist (`font-sans`, default). 16–18px, `leading-relaxed`.
- Numbers/labels: `font-mono` (Geist Mono), `tabular-nums`; kicker labels are `font-mono text-xs uppercase tracking-[0.2em]`.
- Fonts are self-hosted from npm via `next/font` (`src/lib/fonts.ts`). Do not add font or icon CDNs.

## Building blocks (`apps/web/src/components`)

- `box` utility: the bento surface (28px radius, theme border, rest shadow in light mode).
- `TiltBox` (`ui/motion-bits.tsx`): interactive bento box — 3D tilt, cursor glow, accent hard shadow on hover. Pass `accent="var(--pink)"` etc.
- `buttonClasses(variant, size)` (`ui/button.ts`): use on `<button>`, `<a>` and `<Link>` alike. Variants: volt (primary), pink, outline, ghost.
- `Sticker` (`ui/sticker.tsx`): tilted label; colours volt/pink/lilac/chai/cream.
- `Reveal`, `CountUp`, `RollingNumber`, `Magnetic` (`ui/motion-bits.tsx`), `Confetti` (`confetti.tsx`).
- `SectionHeading` (`landing/section-heading.tsx`): kicker + display title + sub.

## Motion rules

- Library: `motion/react`. Springs, not durations (`type: "spring"`, stiffness 120–420). Keep anything timed ≤ 0.6s.
- Animate only `transform` and `opacity` on large elements (height animations only for small accordions/lists).
- Numbers render through MotionValues (`CountUp`, `RollingNumber`) — no setState per frame.
- Everything respects reduced motion: `MotionConfig reducedMotion="user"` in `providers.tsx`; CSS loops are disabled in the `prefers-reduced-motion` block. Auto-playing demos must check `useReducedMotion()` and only run while in view (`useInView`).
- Pointer effects (tilt, magnetic, glow) only for `pointerType === "mouse"`.

## Copy

- Every user-facing string lives in `src/lib/copy.ts` with both `en` and `ur` (Roman Urdu). Components read it with `useCopy()`. Default language is `ur`, switch persists in the `lang` cookie.
- Tone: friendly, short, Gen Z, a little cheeky. Mix English nouns naturally in Roman Urdu ("brands ke saath paid collabs").
- No flag emojis (Windows renders them as letters).

## Accessibility checklist (every PR)

- Text pairs ≥ 4.5:1 (check `/design`). Ink on every bright fill.
- Interactive elements are real `<button>`/`<a>`, with `aria-*` for switches/tabs/radios; visible `:focus-visible` ring (`--focus`).
- Decorative motion/art is `aria-hidden`.
- Layout works at 360px wide with no horizontal scroll; tap targets ≥ 40px.

## Verify visually

Run the site and screenshot desktop (1440×900) and phone (iPhone 14) in both themes and both languages before calling UI work done.
