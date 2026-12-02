"use client";

import { ArrowRight, CalendarDays, Mail } from "lucide-react";
import Link from "next/link";
import type { ReactNode } from "react";
import { usePrefs } from "@/components/providers";
import { fmtNode } from "@/i18n/format-node";
import { LEGAL_UPDATED, legalCopy, type LegalBlock, type LegalDocId } from "@/i18n/legal";
import { cn } from "@/lib/cn";
import { site } from "@/lib/site";

const DOC_HREF: Record<LegalDocId, string> = { privacy: "/privacy", terms: "/terms", deletion: "/data-deletion" };
const DOCS: LegalDocId[] = ["privacy", "terms", "deletion"];

/** The support address as a mail link, styled for the surface it sits on. */
function EmailLink({ className }: { className?: string }) {
  return (
    <a
      href={`mailto:${site.supportEmail}`}
      className={cn("font-semibold underline decoration-2 underline-offset-4 [overflow-wrap:anywhere]", className)}
    >
      {site.supportEmail}
    </a>
  );
}

const withEmail = (text: string): ReactNode =>
  text.includes("{email}") ? fmtNode(text, { email: <EmailLink className="text-fg hover:text-accent-text" /> }) : text;

function Block({ block }: { block: LegalBlock }) {
  if ("p" in block) return <p className="mt-4 max-w-[55ch] leading-relaxed">{withEmail(block.p)}</p>;
  if ("steps" in block) {
    return (
      <ol className="mt-5 max-w-[55ch] space-y-3">
        {block.steps.map((step, i) => (
          <li key={step} className="flex gap-3 leading-relaxed">
            <span
              className="grid size-7 shrink-0 place-items-center rounded-full border-2 border-ink bg-volt font-mono text-sm font-semibold text-ink"
              aria-hidden
            >
              {i + 1}
            </span>
            <span className="pt-0.5">{withEmail(step)}</span>
          </li>
        ))}
      </ol>
    );
  }
  return (
    <ul className="mt-4 max-w-[55ch] space-y-3">
      {block.list.map((item) => (
        <li key={item} className="flex gap-3 leading-relaxed">
          <span className="mt-[0.6em] size-2 shrink-0 rounded-full bg-accent-text" aria-hidden />
          <span>{withEmail(item)}</span>
        </li>
      ))}
    </ul>
  );
}

/**
 * `/privacy`, `/terms` and `/data-deletion`: one readable document in the reader's language (the nav's
 * language switch flips it in place), the three pages linked to each other, a contents list on wide
 * screens and the support address at the end.
 */
export function LegalPage({ doc }: { doc: LegalDocId }) {
  const { lang } = usePrefs();
  const t = legalCopy[lang];
  const page = t.docs[doc];

  return (
    <div className="mx-auto max-w-6xl px-4 pb-24 pt-28 md:px-8 md:pt-36">
      <nav aria-label={t.docsNav}>
        <ul className="flex flex-wrap gap-2">
          {DOCS.map((id) => (
            <li key={id}>
              <Link
                href={DOC_HREF[id]}
                aria-current={id === doc ? "page" : undefined}
                className={cn(
                  "inline-flex h-10 items-center rounded-full border-2 px-4 text-sm font-semibold transition-colors",
                  id === doc ? "border-ink bg-volt text-ink" : "border-line text-muted hover:border-fg hover:text-fg",
                )}
              >
                {t.docNames[id]}
              </Link>
            </li>
          ))}
        </ul>
      </nav>

      <header className="mt-10 max-w-3xl">
        <h1
          // The one accent word in Instrument Serif italic is the design system's headline signature.
          data-impeccable-ignore="italic-serif-display"
          className="text-balance font-display text-[clamp(2.6rem,6.4vw,5rem)] font-extrabold leading-[0.95] tracking-[-0.04em]"
        >
          {page.title} <span className="font-serif font-normal italic text-accent-text">{page.accent}</span>
        </h1>
        <p className="mt-6 max-w-[60ch] text-lg leading-relaxed text-muted">{page.intro}</p>
        <p className="mt-6 inline-flex items-center gap-2 text-sm text-muted">
          <CalendarDays className="size-4 shrink-0" aria-hidden />
          {t.updated}: <time dateTime={LEGAL_UPDATED} className="font-semibold text-fg">{t.updatedDate}</time>
        </p>
      </header>

      <div className="mt-12 grid gap-8 lg:grid-cols-[14rem_minmax(0,1fr)] lg:gap-12">
        <nav aria-label={t.onThisPage} className="hidden lg:block">
          <div className="sticky top-28">
            <p className="text-sm font-semibold">{t.onThisPage}</p>
            <ol className="mt-3 space-y-2 text-sm">
              {page.sections.map((section) => (
                <li key={section.id}>
                  <a
                    href={`#${section.id}`}
                    className="text-muted underline-offset-4 transition-colors hover:text-fg hover:underline"
                  >
                    {section.title}
                  </a>
                </li>
              ))}
            </ol>
          </div>
        </nav>

        <div className="min-w-0">
          <article className="box rounded-3xl p-6 text-[17px] md:p-10">
            {page.sections.map((section, i) => (
              <section
                key={section.id}
                id={section.id}
                aria-labelledby={`${section.id}-title`}
                className={cn("scroll-mt-28", i > 0 && "mt-10 border-t-2 border-line pt-10")}
              >
                <h2
                  id={`${section.id}-title`}
                  className="text-balance font-display text-2xl font-bold leading-tight tracking-[-0.02em] md:text-[1.75rem]"
                >
                  {section.title}
                </h2>
                {section.blocks.map((block, j) => (
                  <Block key={j} block={block} />
                ))}
              </section>
            ))}
          </article>

          <aside
            aria-labelledby="legal-contact"
            className="mt-8 flex flex-col gap-5 rounded-3xl border-2 border-ink bg-volt p-6 text-ink shadow-[4px_4px_0_0_var(--pop-shadow)] md:flex-row md:items-center md:justify-between md:p-8"
          >
            <div className="flex gap-4">
              <span className="grid size-11 shrink-0 place-items-center rounded-full border-2 border-ink bg-cream" aria-hidden>
                <Mail className="size-5" />
              </span>
              <div>
                <h2 id="legal-contact" className="font-display text-xl font-bold tracking-tight">
                  {t.contactTitle}
                </h2>
                <p className="mt-1 max-w-[55ch] leading-relaxed">
                  {fmtNode(t.contactBody, { email: <EmailLink className="text-ink" /> })}
                </p>
              </div>
            </div>
            {doc === "deletion" && (
              <Link
                href="/settings"
                className="inline-flex h-11 shrink-0 items-center justify-center gap-2 rounded-full border-2 border-ink bg-ink px-5 font-display font-bold tracking-tight text-cream transition-transform duration-150 hover:-translate-y-0.5"
              >
                {t.settingsCta} <ArrowRight className="size-4" strokeWidth={2.5} aria-hidden />
              </Link>
            )}
          </aside>
        </div>
      </div>
    </div>
  );
}
