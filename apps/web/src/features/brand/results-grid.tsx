"use client";

import { ChevronLeft, ChevronRight, RefreshCw, SearchX, X } from "lucide-react";
import { useRef, type MouseEvent } from "react";
import { EmptyState } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { fmt } from "@/i18n/format";
import { fmtNode } from "@/i18n/format-node";
import { hasCode } from "@/lib/api/problem";
import type { CreatorPage, Options, Product } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { useCreators } from "./api";
import { CreatorCardSkeleton, CreatorGridCard } from "./creator-card";
import type { FilterChange } from "./filter-bar";
import { activeFilterCount, CLEARED, filtersToParams, GRID_PER_PAGE, toQuery, type Filters } from "./filters";
import { PassUpsell } from "./pass-upsell";

/** Page numbers to show: first, last and a window around the current page, with gaps as null. */
function pageList(current: number, pages: number): (number | null)[] {
  const wanted = new Set([1, pages, current - 1, current, current + 1].filter((n) => n >= 1 && n <= pages));
  const sorted = [...wanted].sort((a, b) => a - b);
  const out: (number | null)[] = [];
  sorted.forEach((n, i) => {
    const prev = sorted[i - 1];
    if (prev !== undefined && n - prev > 1) out.push(null);
    out.push(n);
  });
  return out;
}

/**
 * Grid mode: one page of creator cards for the URL's filters, with skeletons, empty, error and
 * Brand Pass states, and pagination links that also work without JS.
 */
export function ResultsGrid({
  filters,
  onChange,
  hasPass,
  options,
  passProduct,
  initial,
}: {
  filters: Filters;
  onChange: FilterChange;
  hasPass: boolean;
  options: Options | undefined;
  passProduct: Product | undefined;
  /** The server-rendered page, only when it was fetched for exactly these filters. */
  initial: { page?: CreatorPage; passRequired?: boolean } | undefined;
}) {
  const { t: all } = usePrefs();
  const t = all.discover;
  const sectionRef = useRef<HTMLElement>(null);
  const query = toQuery(filters, GRID_PER_PAGE);
  const creators = useCreators(query, initial?.page);

  const removePassFilters = () => onChange({ min_er: "", min_realness: "" }, "push");
  const clearAll = () => onChange(CLEARED, "push");

  function goTo(page: number) {
    onChange({ page }, "push");
    sectionRef.current?.scrollIntoView({ block: "start" });
  }

  const passRequired =
    hasCode(creators.error, "pass_required") || (Boolean(initial?.passRequired) && creators.isPending);
  const data = creators.data;

  let body;
  if (passRequired || (!hasPass && (filters.min_er || filters.min_realness) && !data)) {
    body = <PassUpsell variant="required" product={passProduct} onRemoveFilters={removePassFilters} />;
  } else if (creators.isError && !data) {
    const invalid = hasCode(creators.error, "validation_failed");
    body = (
      <Alert
        tone="error"
        title={invalid ? t.invalidTitle : t.error}
        action={
          invalid ? (
            <button type="button" onClick={clearAll} className={buttonClasses("outline", "sm")}>
              <X className="size-4" aria-hidden /> {t.clear}
            </button>
          ) : (
            <button type="button" onClick={() => creators.refetch()} className={buttonClasses("outline", "sm")}>
              <RefreshCw className="size-4" aria-hidden /> {all.common.retry}
            </button>
          )
        }
      >
        {invalid ? t.invalidBody : null}
      </Alert>
    );
  } else if (!data) {
    body = (
      <ul className="grid gap-5 @xl:grid-cols-2 @4xl:grid-cols-3 @7xl:grid-cols-4" aria-hidden>
        {Array.from({ length: 6 }, (_, i) => (
          <li key={i}>
            <CreatorCardSkeleton />
          </li>
        ))}
      </ul>
    );
  } else {
    const pages = Math.max(1, Math.ceil(data.total / data.per_page));
    const from = data.items.length ? (data.page - 1) * data.per_page + 1 : 0;
    const to = from ? from + data.items.length - 1 : 0;
    const stale = creators.isPlaceholderData;
    body = (
      <>
        <div className="mb-4 flex flex-wrap items-baseline justify-between gap-2" aria-live="polite">
          <h2 className="font-semibold">
            {data.total === 1 ? t.resultsOne : fmt(t.results, { n: data.total.toLocaleString("en-PK") })}
          </h2>
          {stale ? (
            <p className="text-sm text-muted">{t.updating}</p>
          ) : (
            data.items.length > 0 &&
            data.total > data.items.length && (
              <p className="text-sm text-muted">
                {fmtNode(t.resultsRange, {
                  from: <span className="font-mono">{from}</span>,
                  to: <span className="font-mono">{to}</span>,
                  total: <span className="font-mono">{data.total}</span>,
                })}
              </p>
            )
          )}
        </div>

        {data.items.length === 0 ? (
          <EmptyState
            icon={<SearchX />}
            title={t.emptyTitle}
            body={t.emptyBody}
            action={
              (activeFilterCount(filters) > 0 || filters.q) && (
                <button type="button" onClick={clearAll} className={buttonClasses("outline", "sm")}>
                  <X className="size-4" aria-hidden /> {t.clear}
                </button>
              )
            }
          />
        ) : (
          <ul
            aria-busy={stale}
            className={cn(
              "grid gap-5 transition-opacity duration-200 @xl:grid-cols-2 @4xl:grid-cols-3 @7xl:grid-cols-4",
              stale && "opacity-60",
            )}
          >
            {data.items.map((c) => (
              <li key={c.username}>
                <CreatorGridCard creator={c} options={options} />
              </li>
            ))}
          </ul>
        )}

        {pages > 1 && <Pagination filters={filters} page={data.page} pages={pages} onPage={goTo} />}
      </>
    );
  }

  return (
    <section ref={sectionRef} aria-label={t.title} className="@container mt-6 scroll-mt-24">
      {body}
    </section>
  );
}

function Pagination({
  filters,
  page,
  pages,
  onPage,
}: {
  filters: Filters;
  page: number;
  pages: number;
  onPage: (page: number) => void;
}) {
  const t = usePrefs().t.discover;
  const href = (n: number) => {
    const qs = filtersToParams({ ...filters, page: n }).toString();
    return qs ? `/brand/discover?${qs}` : "/brand/discover";
  };
  // Real links (they work without JS); with JS the URL changes in place and the grid refetches.
  const go = (n: number) => (e: MouseEvent<HTMLAnchorElement>) => {
    if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || e.button !== 0) return;
    e.preventDefault();
    onPage(n);
  };
  const edge = "tap-target relative inline-flex h-10 items-center gap-1 rounded-full border-2 px-3 text-sm font-semibold transition-colors";

  return (
    <nav aria-label={t.pages} className="mt-8 flex items-center justify-between gap-3 @xl:justify-center">
      {page > 1 ? (
        <a href={href(page - 1)} onClick={go(page - 1)} rel="prev" className={cn(edge, "border-line hover:border-fg")}>
          <ChevronLeft className="size-4" aria-hidden /> {t.prev}
        </a>
      ) : (
        // Disabled stand-in (hidden from assistive tech): dimmed on purpose, exempt from contrast.
        <span aria-hidden data-impeccable-ignore="low-contrast" className={cn(edge, "border-transparent text-muted opacity-50")}>
          <ChevronLeft className="size-4" /> {t.prev}
        </span>
      )}

      <p className="font-mono text-sm text-muted @xl:hidden">{fmt(t.pageOf, { page, pages })}</p>
      <ul className="hidden items-center gap-1.5 @xl:flex">
        {pageList(page, pages).map((n, i) =>
          n === null ? (
            <li key={`gap-${i}`} aria-hidden className="px-1 font-mono text-sm text-muted">
              …
            </li>
          ) : (
            <li key={n}>
              <a
                href={href(n)}
                onClick={go(n)}
                aria-label={fmt(t.page, { n })}
                aria-current={n === page ? "page" : undefined}
                className={cn(
                  "tap-target relative grid size-10 place-items-center rounded-full border-2 font-mono text-sm font-semibold transition-colors",
                  n === page ? "border-ink bg-volt text-ink" : "border-line hover:border-fg",
                )}
              >
                {n}
              </a>
            </li>
          ),
        )}
      </ul>

      {page < pages ? (
        <a href={href(page + 1)} onClick={go(page + 1)} rel="next" className={cn(edge, "border-line hover:border-fg")}>
          {t.next} <ChevronRight className="size-4" aria-hidden />
        </a>
      ) : (
        <span aria-hidden data-impeccable-ignore="low-contrast" className={cn(edge, "border-transparent text-muted opacity-50")}>
          {t.next} <ChevronRight className="size-4" />
        </span>
      )}
    </nav>
  );
}
