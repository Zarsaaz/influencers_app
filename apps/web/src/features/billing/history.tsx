"use client";

import { ChevronLeft, ChevronRight, ReceiptText, RefreshCw, Zap } from "lucide-react";
import { useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { EmptyState } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { fmtNode } from "@/i18n/format-node";
import type { LedgerEntry, LedgerPage, Order, OrderPage, Product } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatPkr } from "@/lib/money";
import { formatKarachiDate, formatKarachiTime, formatSigned } from "@/lib/numbers";
import type { Lang } from "@/lib/site";
import { HISTORY_PER_PAGE, useLedger, useOrders, type BillingRole } from "./api";
import { MethodIcon, productLabel, productName, StatusChip } from "./labels";

type Tab = "orders" | "ledger";

/**
 * Orders and the Sparks ledger, newest first, 10 per page. Tables from a wide panel down; stacked
 * rows below that (container query, so it follows the panel, not the window). Creators see the
 * ledger tab only when they have ledger rows.
 */
export function History({ role, products, className }: { role: BillingRole; products: Product[]; className?: string }) {
  const t = usePrefs().t.billing;
  const [tab, setTab] = useState<Tab>("orders");
  const [ordersPage, setOrdersPage] = useState(1);
  const [ledgerPage, setLedgerPage] = useState(1);
  const orders = useOrders(ordersPage);
  const ledger = useLedger(ledgerPage);
  const showLedger = role === "brand" || (ledger.data?.total ?? 0) > 0;
  const current: Tab = showLedger ? tab : "orders";

  return (
    <section aria-labelledby="history-title" className={cn("box @container rounded-3xl p-5 md:p-6", className)}>
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h2 id="history-title" className="font-display text-lg font-bold tracking-tight">
          {t.historyTitle}
        </h2>
        {showLedger && <Tabs tab={current} onTab={setTab} />}
      </div>

      <div
        id={`history-${current}`}
        role={showLedger ? "tabpanel" : undefined}
        aria-labelledby={showLedger ? `history-tab-${current}` : undefined}
        className="mt-4"
      >
        {current === "orders" ? (
          <HistoryBody
            query={orders}
            onPage={setOrdersPage}
            empty={
              <EmptyState
                icon={<ReceiptText />}
                title={t.ordersEmptyTitle}
                body={role === "brand" ? t.ordersEmptyBrand : t.ordersEmptyCreator}
              />
            }
            render={(page) => <OrdersList items={page.items} products={products} />}
          />
        ) : (
          <HistoryBody
            query={ledger}
            onPage={setLedgerPage}
            empty={<EmptyState icon={<Zap />} title={t.ledgerEmptyTitle} body={t.ledgerEmptyBody} />}
            render={(page) => <LedgerList items={page.items} products={products} />}
          />
        )}
      </div>
    </section>
  );
}

function Tabs({ tab, onTab }: { tab: Tab; onTab: (tab: Tab) => void }) {
  const t = usePrefs().t.billing;
  const refs = useRef<Record<Tab, HTMLButtonElement | null>>({ orders: null, ledger: null });
  const tabs: { id: Tab; label: string }[] = [
    { id: "orders", label: t.tabOrders },
    { id: "ledger", label: t.tabLedger },
  ];

  // Arrow keys move between tabs (WAI-ARIA tabs pattern, automatic activation).
  function onKeyDown(e: KeyboardEvent<HTMLDivElement>) {
    if (e.key !== "ArrowLeft" && e.key !== "ArrowRight" && e.key !== "Home" && e.key !== "End") return;
    e.preventDefault();
    const i = tabs.findIndex((x) => x.id === tab);
    const next =
      e.key === "Home" ? 0 : e.key === "End" ? tabs.length - 1 : (i + (e.key === "ArrowRight" ? 1 : -1) + tabs.length) % tabs.length;
    const id = tabs[next]?.id ?? "orders";
    onTab(id);
    refs.current[id]?.focus();
  }

  return (
    <div
      role="tablist"
      aria-label={t.historyTabs}
      onKeyDown={onKeyDown}
      className="inline-flex rounded-full border-2 border-line bg-surface p-1"
    >
      {tabs.map(({ id, label }) => (
        <button
          key={id}
          ref={(el) => {
            refs.current[id] = el;
          }}
          id={`history-tab-${id}`}
          type="button"
          role="tab"
          aria-selected={tab === id}
          aria-controls={`history-${id}`}
          tabIndex={tab === id ? 0 : -1}
          onClick={() => onTab(id)}
          className={cn(
            "tap-target relative inline-flex h-9 items-center rounded-full border-2 px-4 text-sm font-semibold transition-colors duration-150",
            tab === id ? "border-ink bg-volt text-ink" : "border-transparent text-muted hover:text-fg",
          )}
        >
          {label}
        </button>
      ))}
    </div>
  );
}

type PageQuery<P> = {
  data: P | undefined;
  isPending: boolean;
  isError: boolean;
  isPlaceholderData: boolean;
  refetch: () => unknown;
};

function HistoryBody<P extends OrderPage | LedgerPage>({
  query,
  onPage,
  empty,
  render,
}: {
  query: PageQuery<P>;
  onPage: (page: number) => void;
  empty: ReactNode;
  render: (page: P) => ReactNode;
}) {
  const all = usePrefs().t;
  if (query.isPending) return <SkeletonRows />;
  if (query.isError || !query.data) {
    return (
      <Alert
        title={all.billing.historyError}
        action={
          <button type="button" onClick={() => query.refetch()} className={buttonClasses("outline", "sm")}>
            <RefreshCw className="size-4" aria-hidden /> {all.common.retry}
          </button>
        }
      />
    );
  }
  const page = query.data;
  if (page.total === 0) return <>{empty}</>;
  return (
    <>
      <div className={cn("transition-opacity duration-150", query.isPlaceholderData && "opacity-60")}>{render(page)}</div>
      <Pager page={page.page} perPage={page.per_page || HISTORY_PER_PAGE} total={page.total} onPage={onPage} />
    </>
  );
}

const th = "px-3 pb-2.5 pt-1 text-xs font-semibold text-muted first:pl-0 last:pr-0";
const td = "px-3 py-3 align-top first:pl-0 last:pr-0";

function When({ iso, inline = false }: { iso: string; inline?: boolean }) {
  return inline ? (
    <span className="font-mono">
      {formatKarachiDate(iso)}, {formatKarachiTime(iso)}
    </span>
  ) : (
    <>
      <span className="block whitespace-nowrap font-mono">{formatKarachiDate(iso)}</span>
      <span className="block font-mono text-xs text-muted">{formatKarachiTime(iso)}</span>
    </>
  );
}

function MethodLabel({ method }: { method: string }) {
  const t = usePrefs().t.billing;
  return (
    <span className="inline-flex items-center gap-1.5 whitespace-nowrap">
      <MethodIcon method={method} className="size-4 shrink-0 text-muted" /> {t.methods[method] ?? method}
    </span>
  );
}

function OrdersList({ items, products }: { items: Order[]; products: Product[] }) {
  const { t: all, lang } = usePrefs();
  const t = all.billing;
  return (
    <>
      <table className="hidden w-full text-left text-sm @2xl:table">
        <caption className="sr-only">{t.tabOrders}</caption>
        <thead className="border-b-2 border-line">
          <tr>
            <th scope="col" className={th}>
              {t.date}
            </th>
            <th scope="col" className={th}>
              {t.product}
            </th>
            <th scope="col" className={cn(th, "text-right")}>
              {t.amount}
            </th>
            <th scope="col" className={cn(th, "pl-8")}>
              {t.method}
            </th>
            <th scope="col" className={th}>
              {t.status}
            </th>
          </tr>
        </thead>
        <tbody className="divide-y divide-line">
          {items.map((o) => (
            <tr key={o.id}>
              <td className={td}>
                <When iso={o.created_at} />
              </td>
              <td className={cn(td, "font-semibold")}>{productName(o.product, products, lang)}</td>
              <td className={cn(td, "whitespace-nowrap text-right font-mono tabular-nums")}>{formatPkr(o.amount_paisa)}</td>
              <td className={cn(td, "pl-8")}>
                <MethodLabel method={o.method} />
              </td>
              <td className={td}>
                <StatusChip status={o.status} />
              </td>
            </tr>
          ))}
        </tbody>
      </table>

      <ul className="divide-y divide-line @2xl:hidden">
        {items.map((o) => (
          <li key={o.id} className="flex items-start justify-between gap-4 py-3 first:pt-0">
            <div className="min-w-0">
              <p className="font-semibold">{productName(o.product, products, lang)}</p>
              <p className="mt-1 text-xs text-muted">
                <When iso={o.created_at} inline />
              </p>
              <p className="mt-1 text-xs text-muted">
                <MethodLabel method={o.method} />
              </p>
            </div>
            <div className="flex shrink-0 flex-col items-end gap-1.5">
              <p className="font-mono font-semibold tabular-nums">{formatPkr(o.amount_paisa)}</p>
              <StatusChip status={o.status} />
            </div>
          </li>
        ))}
      </ul>
    </>
  );
}

/** The API writes the product's English name as the note of purchase rows; show it in the reader's language. */
function ledgerNote(entry: LedgerEntry, products: Product[], lang: Lang): string | null {
  if (!entry.note) return null;
  const product = products.find((p) => p.label_en === entry.note);
  return product ? productLabel(product, lang) : entry.note;
}

function Delta({ n }: { n: number }) {
  return (
    <span className={cn("font-mono font-semibold tabular-nums", n > 0 ? "text-accent-text" : "text-fg")}>
      {formatSigned(n)}
    </span>
  );
}

function LedgerList({ items, products }: { items: LedgerEntry[]; products: Product[] }) {
  const { t: all, lang } = usePrefs();
  const t = all.billing;
  return (
    <>
      <table className="hidden w-full text-left text-sm @2xl:table">
        <caption className="sr-only">{t.tabLedger}</caption>
        <thead className="border-b-2 border-line">
          <tr>
            <th scope="col" className={th}>
              {t.date}
            </th>
            <th scope="col" className={th}>
              {t.reasonCol}
            </th>
            <th scope="col" className={cn(th, "text-right")}>
              {t.change}
            </th>
            <th scope="col" className={cn(th, "pl-8")}>
              {t.note}
            </th>
          </tr>
        </thead>
        <tbody className="divide-y divide-line">
          {items.map((e) => (
            <tr key={e.id}>
              <td className={td}>
                <When iso={e.created_at} />
              </td>
              <td className={cn(td, "font-semibold")}>{t.reasons[e.reason] ?? e.reason}</td>
              <td className={cn(td, "text-right")}>
                <Delta n={e.delta} />
              </td>
              <td className={cn(td, "pl-8 text-muted")}>{ledgerNote(e, products, lang) ?? "-"}</td>
            </tr>
          ))}
        </tbody>
      </table>

      <ul className="divide-y divide-line @2xl:hidden">
        {items.map((e) => {
          const note = ledgerNote(e, products, lang);
          return (
            <li key={e.id} className="flex items-start justify-between gap-4 py-3 first:pt-0">
              <div className="min-w-0">
                <p className="font-semibold">{t.reasons[e.reason] ?? e.reason}</p>
                <p className="mt-1 text-xs text-muted">
                  <When iso={e.created_at} inline />
                </p>
                {note && <p className="mt-1 text-xs text-muted">{note}</p>}
              </div>
              <Delta n={e.delta} />
            </li>
          );
        })}
      </ul>
    </>
  );
}

function Pager({
  page,
  perPage,
  total,
  onPage,
}: {
  page: number;
  perPage: number;
  total: number;
  onPage: (page: number) => void;
}) {
  const t = usePrefs().t.billing;
  const pages = Math.max(1, Math.ceil(total / perPage));
  if (pages <= 1) return null;
  const from = (page - 1) * perPage + 1;
  const to = Math.min(total, page * perPage);
  const edge =
    "tap-target relative inline-flex h-10 items-center gap-1 rounded-full border-2 border-line px-3 text-sm font-semibold transition-colors hover:border-fg disabled:pointer-events-none disabled:border-transparent disabled:text-muted disabled:opacity-50";
  const num = (n: number) => <span className="font-mono">{n}</span>;

  return (
    <nav aria-label={t.pages} className="mt-4 flex items-center justify-between gap-3 border-t-2 border-line pt-4">
      <p className="text-sm text-muted">{fmtNode(t.range, { from: num(from), to: num(to), total: num(total) })}</p>
      <div className="flex gap-2">
        <button type="button" onClick={() => onPage(page - 1)} disabled={page <= 1} className={edge}>
          <ChevronLeft className="size-4" aria-hidden /> <span className="sr-only @md:not-sr-only">{t.prev}</span>
        </button>
        <button type="button" onClick={() => onPage(page + 1)} disabled={page >= pages} className={edge}>
          <span className="sr-only @md:not-sr-only">{t.next}</span> <ChevronRight className="size-4" aria-hidden />
        </button>
      </div>
    </nav>
  );
}

function SkeletonRows() {
  return (
    <ul className="divide-y divide-line" aria-hidden>
      {[0, 1, 2].map((i) => (
        <li key={i} className="flex items-center justify-between gap-4 py-3.5 motion-safe:animate-pulse">
          <span className="flex-1 space-y-2">
            <span className="block h-3.5 w-1/3 rounded-full bg-surface-2" />
            <span className="block h-3 w-1/4 rounded-full bg-surface-2" />
          </span>
          <span className="h-3.5 w-16 rounded-full bg-surface-2" />
        </li>
      ))}
    </ul>
  );
}
