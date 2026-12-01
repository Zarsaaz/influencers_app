import type { ReactNode } from "react";
import { Reveal } from "@/components/ui/motion-bits";
import { cn } from "@/lib/cn";

export function SectionHeading({
  kicker,
  title,
  sub,
  className,
  children,
}: {
  kicker: string;
  title: string;
  sub?: string;
  className?: string;
  children?: ReactNode;
}) {
  return (
    <Reveal className={cn("max-w-3xl", className)}>
      <p className="font-mono text-xs font-semibold uppercase tracking-[0.2em] text-accent-text">✦ {kicker}</p>
      <h2 className="mt-4 font-display text-[clamp(2.4rem,6vw,4.75rem)] font-extrabold leading-[0.92] tracking-[-0.045em]">
        {title}
      </h2>
      {sub && <p className="mt-5 max-w-2xl text-lg leading-relaxed text-muted">{sub}</p>}
      {children}
    </Reveal>
  );
}
