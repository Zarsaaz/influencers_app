"use client";

import { ChevronLeft, ChevronRight } from "lucide-react";
import { fmtNode } from "@/i18n/format-node";

/** Previous / next pager with "1 to 20 of 45" (mono digits). Hidden when everything fits on one page. */
export function Pager({
  page,
  perPage,
  total,
  onPage,
  labels,
}: {
  page: number;
  perPage: number;
  total: number;
  onPage: (page: number) => void;
  labels: { range: string; prev: string; next: string; pages: string };
}) {
  const pages = Math.max(1, Math.ceil(total / Math.max(1, perPage)));
  if (pages <= 1) return null;
  const from = (page - 1) * perPage + 1;
  const to = Math.min(total, page * perPage);
  const edge =
    "tap-target relative inline-flex h-10 items-center gap-1 rounded-full border-2 border-line px-3 text-sm font-semibold transition-colors hover:border-fg disabled:pointer-events-none disabled:border-transparent disabled:text-muted disabled:opacity-50";
  const num = (n: number) => <span className="font-mono">{n}</span>;

  return (
    <nav aria-label={labels.pages} className="@container mt-4 flex items-center justify-between gap-3 border-t-2 border-line pt-4">
      <p className="text-sm text-muted">{fmtNode(labels.range, { from: num(from), to: num(to), total: num(total) })}</p>
      <div className="flex gap-2">
        <button type="button" onClick={() => onPage(page - 1)} disabled={page <= 1} className={edge}>
          <ChevronLeft className="size-4" aria-hidden /> <span className="sr-only @md:not-sr-only">{labels.prev}</span>
        </button>
        <button type="button" onClick={() => onPage(page + 1)} disabled={page >= pages} className={edge}>
          <span className="sr-only @md:not-sr-only">{labels.next}</span> <ChevronRight className="size-4" aria-hidden />
        </button>
      </div>
    </nav>
  );
}
