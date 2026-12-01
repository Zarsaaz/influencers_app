import type { ReactNode } from "react";
import { cn } from "@/lib/cn";

/** Section title + optional sub. No eyebrow/kicker label: the heading carries its own weight. */
export function SectionHeading({
  title,
  sub,
  id,
  className,
  children,
}: {
  title: string;
  sub?: string;
  id?: string;
  className?: string;
  children?: ReactNode;
}) {
  return (
    <div className={cn("max-w-3xl", className)}>
      <h2
        id={id}
        className="font-display text-[clamp(2.4rem,5.6vw,4.5rem)] font-extrabold leading-[0.95] tracking-[-0.04em]"
      >
        {title}
      </h2>
      {sub && <p className="mt-5 max-w-[60ch] text-lg leading-relaxed text-muted">{sub}</p>}
      {children}
    </div>
  );
}
