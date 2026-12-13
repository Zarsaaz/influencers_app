import { cn } from "@/lib/cn";
import { site } from "@/lib/site";

/**
 * CollabSeal logomark: a seal balancing a ball on its nose, drawn as a flat sticker with an ink
 * outline and a hard offset shadow (pink on dark, ink on light). The body is lilac and the ball
 * volt in both themes. The same geometry lives in app/icon.svg and the PNG icons
 * (`pnpm --filter web brand:icons`); keep them in sync.
 */
export function LogoMark({ className, title }: { className?: string; title?: string }) {
  return (
    <svg
      viewBox="0 0 64 64"
      xmlns="http://www.w3.org/2000/svg"
      className={cn("shrink-0", className)}
      role={title ? "img" : undefined}
      aria-hidden={title ? undefined : true}
    >
      {title && <title>{title}</title>}
      <g
        transform="translate(3 3)"
        fill="var(--logo-shadow)"
        stroke="var(--logo-shadow)"
        strokeWidth="3"
        strokeLinejoin="round"
      >
        <path d={BODY} />
        <circle cx="48.4" cy="8.4" r="5.8" />
      </g>
      <path d={BODY} fill="var(--lilac)" stroke="var(--ink)" strokeWidth="3" strokeLinejoin="round" />
      <path d={FLIPPER} fill="var(--lilac)" stroke="var(--ink)" strokeWidth="2.6" strokeLinejoin="round" />
      <circle cx="40" cy="19.6" r="2.4" fill="var(--ink)" />
      <circle cx="39.3" cy="18.8" r="0.75" fill="var(--cream)" />
      <ellipse cx="49" cy="19.6" rx="2.2" ry="1.7" fill="var(--ink)" transform="rotate(-30 49 19.6)" />
      <circle cx="48.4" cy="8.4" r="5.8" fill="var(--volt)" stroke="var(--ink)" strokeWidth="3" />
    </svg>
  );
}

const BODY =
  "M50.2 21.6C50 22.6 48.6 23.1 47.6 23.6C46.6 24.1 45.1 24 44.2 24.8C43.3 25.6 42.3 26.5 42.2 28.2C42.1 29.9 43.1 32.8 43.4 35.2C43.7 37.6 44.6 40.1 44.2 42.6C43.8 45.1 43 48.2 41.2 50.2C39.4 52.2 36.2 53.7 33.4 54.6C30.6 55.5 27 55.6 24.4 55.6C21.8 55.6 19.6 54.3 17.6 54.8C15.6 55.3 14.3 57.6 12.4 58.4C10.5 59.2 6.9 60.2 6.4 59.4C5.9 58.6 9.1 55.6 9.2 53.8C9.3 52 6.2 49.1 6.8 48.4C7.4 47.7 11.2 49.9 12.8 49.6C14.4 49.3 15.1 48.5 16.2 46.6C17.3 44.7 18.2 41.1 19.6 38.2C21 35.3 22.9 32 24.6 29.2C26.3 26.4 27.9 23.5 29.6 21.4C31.3 19.3 32.8 17.6 34.6 16.4C36.4 15.2 38.8 14.4 40.6 14.2C42.4 14 44.2 14.6 45.6 15.2C47 15.8 48 16.5 48.8 17.6C49.6 18.7 50.4 20.6 50.2 21.6Z";
const FLIPPER = "M32.6 41.2C34.6 45.8 38.6 50.2 44.6 51.8C45.4 47.6 42.4 42.8 37.4 39.8Z";

/** Full lockup: mark + "collab" (Bricolage) + "seal" (Instrument Serif italic). Scales with font-size. */
export function Logo({ className, markOnly = false }: { className?: string; markOnly?: boolean }) {
  if (markOnly) return <LogoMark className={cn("size-[1.1em]", className)} title={site.name} />;
  return (
    <span className={cn("inline-flex items-center gap-[0.22em] leading-none", className)}>
      <LogoMark className="size-[1.1em]" />
      <span className="inline-flex items-baseline">
        <span className="font-display font-extrabold tracking-[-0.04em]">{site.wordmark.first}</span>
        <span className="font-serif italic text-accent-text">{site.wordmark.second}</span>
      </span>
      <span className="sr-only">{site.name}</span>
    </span>
  );
}
