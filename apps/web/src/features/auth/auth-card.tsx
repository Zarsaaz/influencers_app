import type { ReactNode } from "react";

/** The one solid card every auth page sits in. */
export function AuthCard({
  title,
  sub,
  children,
  footer,
}: {
  title: string;
  sub?: ReactNode;
  children: ReactNode;
  footer?: ReactNode;
}) {
  return (
    <>
      <section className="box p-6 md:p-8">
        <h1 className="font-display text-3xl font-extrabold leading-[1.05] tracking-[-0.04em] md:text-4xl">{title}</h1>
        {sub && <p className="mt-2 leading-relaxed text-muted">{sub}</p>}
        <div className="mt-7">{children}</div>
      </section>
      {footer && <div className="mt-6 text-center text-sm text-muted">{footer}</div>}
    </>
  );
}

/** Inline text link inside auth copy. */
export const authLinkClass =
  "font-semibold text-fg underline decoration-2 underline-offset-4 hover:text-accent-text";
