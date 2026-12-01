import { ArrowLeft } from "lucide-react";
import type { Metadata } from "next";
import Link from "next/link";
import { Marquee } from "@/components/landing/marquee";
import { SwipeDeck } from "@/components/landing/swipe-deck";
import { buttonClasses, type ButtonVariant } from "@/components/ui/button";
import { CountUp, TiltBox } from "@/components/ui/motion-bits";
import { Sticker, type StickerColor } from "@/components/ui/sticker";
import { Wordmark } from "@/components/wordmark";
import { contrast, grade } from "@/lib/contrast";
import { MotionPlayground } from "./playground";

export const metadata: Metadata = { title: "Design system", robots: { index: false } };

const SWATCHES = [
  { name: "Ink", token: "--ink", hex: "#0b0a10", use: "Dark background, text on bright fills" },
  { name: "Cream", token: "--cream", hex: "#f5f0e6", use: "Text on dark, light-mode background" },
  { name: "Volt", token: "--volt", hex: "#d4ff3a", use: "Primary CTA, accent text on dark" },
  { name: "Bubblegum", token: "--pink", hex: "#ff5cc8", use: "Highlights, secondary CTA, chips" },
  { name: "Ultra violet", token: "--violet", hex: "#7b5cff", use: "Glows, gradients, big shapes (not small text)" },
  { name: "Grape", token: "--grape", hex: "#4a2bd6", use: "Large panels carrying cream text" },
  { name: "Lilac", token: "--lilac", hex: "#b9a8ff", use: "Sticker & stat fills" },
  { name: "Chai", token: "--chai", hex: "#ff9a3c", use: "Warnings, barter tag, desi warmth" },
];

// Every text/background pair the UI actually uses.
const PAIRS = [
  { label: "Body text · dark", fg: "#f5f0e6", bg: "#0b0a10" },
  { label: "Muted text · dark surface", fg: "#aaa3ba", bg: "#15131c" },
  { label: "Accent text · dark", fg: "#d4ff3a", bg: "#0b0a10" },
  { label: "Button · volt", fg: "#0b0a10", bg: "#d4ff3a" },
  { label: "Chip · pink", fg: "#0b0a10", bg: "#ff5cc8" },
  { label: "Sticker · lilac", fg: "#0b0a10", bg: "#b9a8ff" },
  { label: "Sticker · chai", fg: "#0b0a10", bg: "#ff9a3c" },
  { label: "Panel · grape", fg: "#f5f0e6", bg: "#4a2bd6" },
  { label: "Body text · light", fg: "#0b0a10", bg: "#f5f0e6" },
  { label: "Muted text · light", fg: "#57516a", bg: "#f5f0e6" },
  { label: "Accent text · light", fg: "#5a3df0", bg: "#f5f0e6" },
  { label: "Error text · light", fg: "#a8420a", bg: "#fffcf5" },
];

const BUTTONS: ButtonVariant[] = ["volt", "pink", "outline", "ghost"];
const STICKERS: StickerColor[] = ["volt", "pink", "lilac", "chai", "cream"];

export default function DesignPage() {
  return (
    <main id="main" className="mx-auto max-w-7xl px-4 pb-32 pt-10 md:px-8">
      <header className="flex items-center justify-between">
        <Link href="/" className={buttonClasses("outline", "sm")}>
          <ArrowLeft className="size-4" /> Home
        </Link>
        <span className="text-2xl">
          <Wordmark />
        </span>
      </header>

      <section className="mt-16">
        <p className="font-mono text-xs font-semibold uppercase tracking-[0.2em] text-accent-text">✦ Design system v0.1</p>
        <h1 className="mt-4 font-display text-[clamp(3rem,8vw,6.5rem)] font-extrabold leading-[0.88] tracking-[-0.05em]">
          Loud. Real. <span className="font-serif font-normal italic text-accent-text">Desi</span> Gen Z.
        </h1>
        <p className="mt-6 max-w-2xl text-lg text-muted">
          Dark-first, bold type, everything in boxes, hard offset shadows, tilted stickers and springy motion. Rules
          below are the source of truth for every page.
        </p>
      </section>

      <Block title="Colour">
        <div className="grid grid-cols-2 gap-4 md:grid-cols-4">
          {SWATCHES.map((s) => (
            <div key={s.token} className="box overflow-hidden">
              <div className="h-28 border-b-2 border-ink" style={{ background: s.hex }} />
              <div className="p-4">
                <p className="font-display text-lg font-bold">{s.name}</p>
                <p className="font-mono text-xs text-muted">
                  {s.hex} · var({s.token})
                </p>
                <p className="mt-2 text-sm text-muted">{s.use}</p>
              </div>
            </div>
          ))}
        </div>
      </Block>

      <Block title="Contrast (WCAG 2.2)" sub="Computed live from the token values. Normal text needs ≥ 4.5:1.">
        <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
          {PAIRS.map((p) => {
            const ratio = contrast(p.fg, p.bg);
            const g = grade(ratio);
            return (
              <div
                key={p.label}
                className="flex items-center justify-between rounded-2xl border-2 border-ink px-4 py-3"
                style={{ background: p.bg, color: p.fg }}
              >
                <span className="font-semibold">{p.label}</span>
                <span className="font-mono text-sm font-bold">
                  {ratio.toFixed(2)} · {g}
                </span>
              </div>
            );
          })}
        </div>
      </Block>

      <Block title="Type">
        <div className="box space-y-8 p-8">
          <Specimen meta="Display · Bricolage Grotesque 800 · −5% tracking">
            <p className="font-display text-7xl font-extrabold leading-[0.9] tracking-[-0.05em] md:text-8xl">Deal pakki.</p>
          </Specimen>
          <Specimen meta="Accent · Instrument Serif italic — one or two words, never body copy">
            <p className="font-serif text-6xl italic text-accent-text">asli creators</p>
          </Specimen>
          <Specimen meta="Body · Geist 400/500 · 16–18px · 1.6 line-height">
            <p className="max-w-2xl text-lg leading-relaxed">
              2k–50k followers aur achhi engagement? Brands aap hi ko dhoond rahe hain. Verified stats, saaf offers,
              waqt par payment.
            </p>
          </Specimen>
          <Specimen meta="Numbers & labels · Geist Mono · tabular">
            <p className="font-mono text-3xl font-semibold tabular-nums">PKR 1,199 · 92/100 · 71:59:59</p>
          </Specimen>
        </div>
      </Block>

      <Block title="Buttons & stickers" sub="Hard shadow lifts on hover, presses flat on click.">
        <div className="box flex flex-wrap items-center gap-5 p-8">
          {BUTTONS.map((v) => (
            <button key={v} type="button" className={buttonClasses(v, "md")}>
              {v}
            </button>
          ))}
          <button type="button" className={buttonClasses("volt", "lg")}>
            Large
          </button>
          <button type="button" className={buttonClasses("pink", "sm")}>
            Small
          </button>
        </div>
        <div className="box mt-4 flex flex-wrap items-center gap-4 p-8">
          {STICKERS.map((c, i) => (
            <Sticker key={c} color={c} rotate={i % 2 ? 4 : -4}>
              ✓ {c}
            </Sticker>
          ))}
        </div>
      </Block>

      <Block title="Boxes" sub="Bento surfaces: hover for 3D tilt, cursor glow and the accent hard shadow.">
        <div className="grid gap-4 md:grid-cols-3">
          {[
            { accent: "var(--volt)", label: "Volt accent", n: 92 },
            { accent: "var(--pink)", label: "Pink accent", n: 499 },
            { accent: "var(--lilac)", label: "Lilac accent", n: 72 },
          ].map((b) => (
            <TiltBox key={b.label} accent={b.accent} className="p-8">
              <CountUp value={b.n} className="font-display text-6xl font-extrabold tracking-[-0.05em]" />
              <p className="mt-4 font-display text-xl font-bold">{b.label}</p>
              <p className="mt-1 text-sm text-muted">radius 28px · border 1.5px (2px light) · shadow 8px on hover</p>
            </TiltBox>
          ))}
        </div>
      </Block>

      <Block title="Motion" sub="Springs, not easings. Only transform + opacity. Everything respects “reduce motion”.">
        <div className="grid gap-6 lg:grid-cols-2">
          <MotionPlayground />
          <div className="box grid place-items-center p-8">
            <SwipeDeck />
          </div>
        </div>
      </Block>
      <div className="-mx-4 md:-mx-8">
        <Marquee />
      </div>

      <Block title="Rules">
        <div className="grid gap-4 md:grid-cols-2">
          <Rules
            title="Do"
            color="volt"
            items={[
              "Ink text on every bright fill (volt, pink, lilac, chai)",
              "One serif-italic accent word per headline, max",
              "Wrap content in boxes; give interactive ones a hover shadow",
              "Use springs for movement; keep durations under ~0.6s",
              "Write copy in both Roman Urdu and English",
            ]}
          />
          <Rules
            title="Don't"
            color="pink"
            items={[
              "Small text on violet (3.8:1) — use grape for text panels",
              "Animate width/height/top/left on big elements",
              "Use flag emojis in UI (Windows shows letters)",
              "Use more than two accent colours inside one box",
              "Add third-party font or icon CDNs",
            ]}
          />
        </div>
      </Block>
    </main>
  );
}

function Block({ title, sub, children }: { title: string; sub?: string; children: React.ReactNode }) {
  return (
    <section className="mt-24">
      <h2 className="font-display text-4xl font-extrabold tracking-[-0.04em] md:text-5xl">{title}</h2>
      {sub && <p className="mt-2 text-muted">{sub}</p>}
      <div className="mt-8">{children}</div>
    </section>
  );
}

function Specimen({ meta, children }: { meta: string; children: React.ReactNode }) {
  return (
    <div>
      <p className="mb-3 font-mono text-xs uppercase tracking-widest text-muted">{meta}</p>
      {children}
    </div>
  );
}

function Rules({ title, color, items }: { title: string; color: StickerColor; items: string[] }) {
  return (
    <div className="box p-8">
      <Sticker color={color} rotate={-3}>
        {title}
      </Sticker>
      <ul className="mt-6 space-y-3">
        {items.map((i) => (
          <li key={i} className="flex gap-3">
            <span aria-hidden>{color === "volt" ? "✓" : "✕"}</span>
            {i}
          </li>
        ))}
      </ul>
    </div>
  );
}
