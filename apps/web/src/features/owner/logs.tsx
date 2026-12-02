"use client";

import { useQueryClient } from "@tanstack/react-query";
import { ChevronRight, CircleAlert, CircleX, ScrollText } from "lucide-react";
import { useCallback, useId, useState } from "react";
import { EmptyState } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { FilterTabs, pick, SearchBox, useUrlParams } from "@/features/admin/parts";
import { cn } from "@/lib/cn";
import { ownerKeys, useLogs } from "./api";
import { shortStamp } from "./format";
import { FilterRow, LoadFailed, LoadMore, RefreshButton, SectionHeader } from "./parts";
import type { PlatformLogItem as LogItem } from "@/lib/api/types";

const LEVELS = ["all", "warn", "error"] as const;
type Level = (typeof LEVELS)[number];

/** /owner/logs?level=&q=: captured WARN/ERROR lines, newest first, searchable, paged on demand. */
export function OwnerLogs() {
  const { t: all } = usePrefs();
  const t = all.owner.logs;
  const url = useUrlParams();
  const level = pick<Level>(url.get("level"), LEVELS, "all");
  const q = url.get("q").slice(0, 100);
  const query = useLogs(level, q);
  const queryClient = useQueryClient();
  const items = query.data?.pages.flatMap((p) => p.items) ?? [];
  const onSearch = useCallback((next: string) => url.set({ q: next || null }), [url]);

  return (
    <>
      <SectionHeader
        title={t.title}
        sub={t.sub}
        actions={
          <RefreshButton
            busy={query.isFetching && !query.isFetchingNextPage}
            onClick={() => queryClient.resetQueries({ queryKey: ownerKeys.logs(level, q) })}
          />
        }
      />
      <FilterRow>
        <FilterTabs
          label={t.level}
          value={level}
          options={LEVELS.map((l) => ({ value: l, label: t.levels[l] ?? l }))}
          onChange={(l) => url.set({ level: l === "all" ? null : l })}
        />
        <SearchBox value={q} onCommit={onSearch} label={t.search} placeholder={t.searchPlaceholder} className="w-full sm:w-80" />
      </FilterRow>
      <section className="box rounded-3xl p-3 md:p-4">
        {query.isPending ? (
          <ul className="divide-y divide-line" aria-hidden>
            {Array.from({ length: 8 }, (_, i) => (
              <li key={i} className="flex items-center gap-3 px-2 py-3 motion-safe:animate-pulse">
                <span className="h-3 w-16 rounded-full bg-surface-2" />
                <span className="h-6 w-14 rounded-full bg-surface-2" />
                <span className="h-3 flex-1 rounded-full bg-surface-2" />
              </li>
            ))}
          </ul>
        ) : query.isError && !items.length ? (
          <div className="p-2">
            <LoadFailed onRetry={() => query.refetch()} />
          </div>
        ) : items.length === 0 ? (
          <div className="p-2">
            <EmptyState icon={<ScrollText />} title={t.none} body={t.noneBody} />
          </div>
        ) : (
          <>
            <ol className="divide-y divide-line">
              {items.map((item) => (
                <LogRow key={item.id} item={item} />
              ))}
            </ol>
            <LoadMore hasMore={Boolean(query.hasNextPage)} loading={query.isFetchingNextPage} onMore={() => query.fetchNextPage()} />
          </>
        )}
      </section>
    </>
  );
}

function LevelChip({ level }: { level: string }) {
  const t = usePrefs().t.owner.logs;
  const error = level === "error";
  const Icon = error ? CircleX : CircleAlert;
  return (
    <span
      className={cn(
        "inline-flex h-6 shrink-0 items-center gap-1 rounded-full border-2 border-ink px-2 text-[11px] font-bold uppercase tracking-wide text-ink",
        error ? "bg-pink" : "bg-chai",
      )}
    >
      <Icon className="size-3" aria-hidden /> {t.levels[level] ?? level}
    </span>
  );
}

/** One line; expands in place to the request id and the captured fields. */
function LogRow({ item }: { item: LogItem }) {
  const t = usePrefs().t.owner.logs;
  const [open, setOpen] = useState(false);
  const panelId = useId();
  const fields = Object.entries(item.fields);

  return (
    <li>
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        aria-expanded={open}
        aria-controls={panelId}
        className="grid w-full grid-cols-[auto_minmax(0,1fr)] items-start gap-x-3 gap-y-1 rounded-xl px-2 py-2.5 text-left transition-colors hover:bg-surface-2 md:grid-cols-[7.5rem_auto_minmax(0,14rem)_minmax(0,1fr)_auto] md:items-center"
      >
        <time dateTime={item.at} className="whitespace-nowrap font-mono text-xs text-muted">
          {shortStamp(item.at)}
        </time>
        <span className="justify-self-end md:justify-self-start">
          <LevelChip level={item.level} />
        </span>
        <span className="col-span-2 truncate font-mono text-xs text-muted md:col-span-1" title={item.target}>
          {item.target}
        </span>
        <span className="col-span-2 font-mono text-[13px] leading-snug [overflow-wrap:anywhere] md:col-span-1 md:truncate">
          {item.message}
        </span>
        <ChevronRight
          className={cn("hidden size-4 text-muted transition-transform duration-150 md:block", open && "rotate-90")}
          aria-hidden
        />
        <span className="sr-only">{t.expand}</span>
      </button>
      {open && (
        <div id={panelId} className="mx-2 mb-3 rounded-2xl bg-surface-2 p-4 text-sm">
          <p className="font-mono text-[13px] leading-relaxed [overflow-wrap:anywhere]">{item.message}</p>
          <dl className="mt-3 grid gap-x-4 gap-y-1.5 sm:grid-cols-[8rem_minmax(0,1fr)]">
            <dt className="text-muted">{t.target}</dt>
            <dd className="font-mono text-xs [overflow-wrap:anywhere]">{item.target}</dd>
            <dt className="text-muted">{t.requestId}</dt>
            <dd className="font-mono text-xs [overflow-wrap:anywhere]">{item.request_id ?? <span className="text-muted">-</span>}</dd>
            <dt className="text-muted">{t.fields}</dt>
            <dd className="min-w-0">
              {fields.length === 0 ? (
                <span className="text-muted">{t.noFields}</span>
              ) : (
                <dl className="space-y-0.5 font-mono text-xs">
                  {fields.map(([k, v]) => (
                    <div key={k} className="flex gap-2">
                      <dt className="shrink-0 text-muted">{k}</dt>
                      <dd className="min-w-0 whitespace-pre-wrap [overflow-wrap:anywhere]">
                        {typeof v === "string" ? v : JSON.stringify(v)}
                      </dd>
                    </div>
                  ))}
                </dl>
              )}
            </dd>
          </dl>
        </div>
      )}
    </li>
  );
}
