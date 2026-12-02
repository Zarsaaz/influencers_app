import type { ReactNode } from "react";
import { cn } from "@/lib/cn";

/** Page title row: one h1, an optional sub line and actions on the right. */
export function PageHeader({ title, sub, actions }: { title: string; sub?: string; actions?: ReactNode }) {
  return (
    <div className="mb-8 flex flex-col gap-4 sm:flex-row sm:items-end sm:justify-between">
      <div className="min-w-0">
        <h1 className="font-display text-3xl font-extrabold leading-[1.05] tracking-[-0.04em] md:text-4xl">{title}</h1>
        {sub && <p className="mt-2 text-muted">{sub}</p>}
      </div>
      {actions && <div className="flex shrink-0 flex-wrap gap-3">{actions}</div>}
    </div>
  );
}

/** Solid section box with a small heading. */
export function Panel({
  title,
  children,
  className,
  headingLevel: H = "h2",
}: {
  title?: string;
  children: ReactNode;
  className?: string;
  headingLevel?: "h2" | "h3";
}) {
  return (
    <section className={cn("box rounded-3xl p-5 md:p-6", className)}>
      {title && <H className="font-display text-lg font-bold tracking-tight">{title}</H>}
      <div className={title ? "mt-4" : undefined}>{children}</div>
    </section>
  );
}

/** Empty state that teaches: what will show up here, and the one thing to do next. */
export function EmptyState({
  icon,
  title,
  titleAs: Title = "p",
  body,
  action,
  children,
}: {
  icon: ReactNode;
  title: string;
  /** "h1" when the empty state is the whole page (a not-found state), so the page keeps one h1. */
  titleAs?: "p" | "h1" | "h2" | "h3";
  body: string;
  action?: ReactNode;
  children?: ReactNode;
}) {
  return (
    // Container query, not a viewport breakpoint: empty states sit in narrow dashboard
    // columns too, where a row layout would squeeze the text to one word per line.
    // A dashed placeholder well, not a card (the detector reads any bordered box in a panel as one).
    <div data-impeccable-ignore="nested-cards" className="@container rounded-2xl border-2 border-dashed border-line">
      <div className="flex flex-col items-start gap-4 px-5 py-8 md:px-6 @lg:flex-row @lg:items-center @lg:gap-5">
        <span
          className="grid size-12 shrink-0 place-items-center rounded-full bg-surface-2 text-accent-text [&>svg]:size-6"
          aria-hidden
        >
          {icon}
        </span>
        <div className="min-w-0 flex-1">
          <Title className="font-semibold">{title}</Title>
          <p className="mt-1 max-w-[60ch] text-sm leading-relaxed text-muted">{body}</p>
          {children}
        </div>
        {action && <div className="shrink-0">{action}</div>}
      </div>
    </div>
  );
}
