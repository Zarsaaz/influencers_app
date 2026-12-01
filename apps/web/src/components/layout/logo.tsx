import { cn } from "@/lib/cn";
import { site } from "@/lib/site";

/**
 * DealPakki logomark: a price tag (the deal) carrying a check (pakki = confirmed),
 * tilted like a sticker with a hard offset shadow. Shadow and hole colours follow the theme.
 * The same geometry lives in app/icon.svg; keep them in sync.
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
      <g transform="rotate(-12 32 32)">
        <path
          d={TAG}
          transform="translate(3.5 3.5)"
          fill="var(--logo-shadow)"
          stroke="var(--logo-shadow)"
          strokeWidth="3.5"
          strokeLinejoin="round"
        />
        <path d={TAG} fill="var(--volt)" stroke="var(--ink)" strokeWidth="3.5" strokeLinejoin="round" />
        <circle cx="20" cy="32" r="3.6" fill="var(--bg)" stroke="var(--ink)" strokeWidth="3" />
        <path
          d="M30 33.5l6.5 6.5L49 26"
          fill="none"
          stroke="var(--ink)"
          strokeWidth="5.5"
          strokeLinecap="round"
          strokeLinejoin="round"
        />
      </g>
    </svg>
  );
}

const TAG = "M24 12h26a7 7 0 0 1 7 7v26a7 7 0 0 1-7 7H24L8 32Z";

/** Full lockup: mark + "deal" (Bricolage) + "pakki" (Instrument Serif italic). Scales with font-size. */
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
