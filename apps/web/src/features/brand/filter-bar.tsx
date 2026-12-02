"use client";

import { ArrowDownWideNarrow, LockKeyhole, Search, SlidersHorizontal, X } from "lucide-react";
import { useEffect, useId, useState, type FormEvent } from "react";
import { usePrefs } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";
import { SelectField, TextField } from "@/components/ui/field";
import { Switch } from "@/components/ui/switch";
import { optionLabel } from "@/features/creator/labels";
import { fmt } from "@/i18n/format";
import type { Options, Product } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatCompact } from "@/lib/numbers";
import { useLeaveSafeTimeout } from "@/lib/use-leave-safe-timeout";
import {
  activeFilterCount,
  CLEARED,
  ER_PRESETS,
  FOLLOWER_MAX_PRESETS,
  FOLLOWER_MIN_PRESETS,
  QUERY_MAX,
  REALNESS_PRESETS,
  SORTS,
  usesPassFilters,
  type Filters,
  type Sort,
} from "./filters";
import { PassUpsell } from "./pass-upsell";

/**
 * Applies a change to the filters in the URL. The patch is merged into the URL as it is at call
 * time (not into a possibly stale render), and the page resets to 1 unless the patch sets one.
 */
export type FilterChange = (patch: Partial<Filters>, history: "push" | "replace") => void;

const SEARCH_DEBOUNCE_MS = 350;

const normalizeQ = (q: string) => q.replace(/\s+/g, " ").trim().slice(0, QUERY_MAX);

/** Preset choices plus the current value when a link carried a non-preset one. */
function presetOptions(presets: readonly number[], current: string, label: (n: number) => string, any: string) {
  const values: number[] = [...presets];
  if (current && !values.includes(Number(current))) values.push(Number(current));
  values.sort((a, b) => a - b);
  return [{ value: "", label: any }, ...values.map((n) => ({ value: String(n), label: label(n) }))];
}

/**
 * The discovery filter bar, synced to the URL by the parent. It is a real GET form, so without JS
 * pressing Enter still applies every field. Brand Pass filters stay visible but locked for brands
 * without a pass, with the upsell right underneath. On narrow panels the filters fold away behind
 * a "Filters (n)" button.
 */
export function FilterBar({
  filters,
  onChange,
  hasPass,
  options,
  passProduct,
  folded = false,
}: {
  filters: Filters;
  onChange: FilterChange;
  hasPass: boolean;
  options: Options | undefined;
  passProduct: Product | undefined;
  /** Keep the filters behind the toggle at every width (swipe mode keeps the deck in view). */
  folded?: boolean;
}) {
  const { t: all, lang } = usePrefs();
  const t = all.discover;
  const panelId = useId();
  const [open, setOpen] = useState(false);

  // Search is typed locally and committed after a pause; a URL change (back button) resets it.
  const [q, setQ] = useState(filters.q);
  const [seenQ, setSeenQ] = useState(filters.q);
  if (filters.q !== seenQ) {
    setSeenQ(filters.q);
    if (normalizeQ(q) !== filters.q) setQ(filters.q);
  }
  // A search still waiting to apply never outlives the page: a card clicked right after typing wins.
  const later = useLeaveSafeTimeout();
  useEffect(() => {
    const next = normalizeQ(q);
    if (next === filters.q) return;
    return later(() => onChange({ q: next }, "replace"), SEARCH_DEBOUNCE_MS);
  }, [q, filters.q, onChange, later]);

  function set<K extends keyof Filters>(key: K, value: Filters[K]) {
    onChange({ q: normalizeQ(q), [key]: value }, "push");
  }

  function onSubmit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const next = normalizeQ(q);
    if (next !== filters.q) onChange({ q: next }, "push");
  }

  const count = activeFilterCount(filters);
  const niches = options?.niches ?? [];
  const cities = options?.cities ?? [];
  const keyOptions = (items: typeof niches, current: string, any: string) => {
    const list = items.map((o) => ({ value: o.key, label: optionLabel(o, lang) }));
    if (current && !items.some((o) => o.key === current)) list.push({ value: current, label: current });
    return [{ value: "", label: any }, ...list];
  };
  const lockedHint = (
    <span className="inline-flex items-center gap-1.5 font-semibold">
      <LockKeyhole className="size-3.5" aria-hidden /> {t.locked}
    </span>
  );

  return (
    <form
      role="search"
      aria-label={t.filtersLabel}
      action="/brand/discover"
      method="get"
      onSubmit={onSubmit}
      className="box @container rounded-3xl p-4 md:p-5"
    >
      <div className="flex flex-col gap-3 @2xl:flex-row @2xl:items-end">
        <TextField
          className="min-w-0 flex-1"
          label={t.search}
          icon={<Search />}
          type="search"
          name="q"
          value={q}
          onChange={(e) => setQ(e.target.value)}
          placeholder={t.searchPlaceholder}
          maxLength={QUERY_MAX}
          autoComplete="off"
          spellCheck={false}
          enterKeyHint="search"
        />
        <div className="flex items-end gap-3">
          <SelectField
            className="min-w-0 flex-1 @2xl:w-52 @2xl:flex-none"
            label={t.sort}
            icon={<ArrowDownWideNarrow />}
            name="sort"
            value={filters.sort}
            onChange={(e) => set("sort", e.target.value as Sort)}
            options={SORTS.map((s) => ({ value: s, label: t.sorts[s] ?? s }))}
          />
          <button
            type="button"
            onClick={() => setOpen((v) => !v)}
            aria-expanded={open}
            aria-controls={panelId}
            className={buttonClasses("outline", "md", cn("shrink-0 px-4", !folded && "@3xl:hidden"))}
          >
            <SlidersHorizontal className="size-[18px]" aria-hidden />
            {open ? t.hideFilters : count ? fmt(t.showFiltersCount, { n: count }) : t.showFilters}
          </button>
        </div>
      </div>

      <div id={panelId} className={cn(
          "mt-4 border-t-[length:var(--box-border)] border-line pt-4",
          !open && (folded ? "hidden" : "hidden @3xl:block"),
        )}>
        <div className="grid gap-4 @md:grid-cols-2 @3xl:grid-cols-3 @5xl:grid-cols-4">
          <SelectField
            label={t.niche}
            name="niche"
            value={filters.niche}
            onChange={(e) => set("niche", e.target.value)}
            options={keyOptions(niches, filters.niche, t.nicheAny)}
          />
          <SelectField
            label={t.city}
            name="city"
            value={filters.city}
            onChange={(e) => set("city", e.target.value)}
            options={keyOptions(cities, filters.city, t.cityAny)}
          />
          <SelectField
            label={t.minFollowers}
            name="min_followers"
            value={filters.min_followers}
            onChange={(e) => {
              const min = e.target.value;
              // Keep the range valid: a new minimum above the maximum drops the maximum.
              const max = min && filters.max_followers && Number(min) > Number(filters.max_followers) ? "" : filters.max_followers;
              onChange({ q: normalizeQ(q), min_followers: min, max_followers: max }, "push");
            }}
            options={presetOptions(
              FOLLOWER_MIN_PRESETS,
              filters.min_followers,
              (n) => fmt(t.followersMin, { n: formatCompact(n) }),
              t.any,
            )}
          />
          <SelectField
            label={t.maxFollowers}
            name="max_followers"
            value={filters.max_followers}
            onChange={(e) => {
              const max = e.target.value;
              const min = max && filters.min_followers && Number(filters.min_followers) > Number(max) ? "" : filters.min_followers;
              onChange({ q: normalizeQ(q), min_followers: min, max_followers: max }, "push");
            }}
            options={presetOptions(
              FOLLOWER_MAX_PRESETS,
              filters.max_followers,
              (n) => fmt(t.followersMax, { n: formatCompact(n) }),
              t.any,
            )}
          />
          <SelectField
            label={t.minEr}
            name="min_er"
            value={filters.min_er}
            disabled={!hasPass}
            onChange={(e) => set("min_er", e.target.value)}
            options={presetOptions(ER_PRESETS, filters.min_er, (n) => fmt(t.minErOption, { n }), t.any)}
            hint={hasPass ? undefined : lockedHint}
          />
          <SelectField
            label={t.minRealness}
            name="min_realness"
            value={filters.min_realness}
            disabled={!hasPass}
            onChange={(e) => set("min_realness", e.target.value)}
            options={presetOptions(REALNESS_PRESETS, filters.min_realness, (n) => fmt(t.minRealnessOption, { n }), t.any)}
            hint={hasPass ? undefined : lockedHint}
          />
          <div className="@md:col-span-2 @3xl:col-span-1 @3xl:pt-[1.625rem]">
            <Switch
              label={t.paidOnly}
              description={t.paidOnlyHint}
              name="paid_only"
              checked={filters.paid_only}
              onChange={(v) => set("paid_only", v)}
            />
          </div>
        </div>

        {/* With Brand Pass filters already in the URL, the results show the full upsell instead. */}
        {!hasPass && !usesPassFilters(filters) && <PassUpsell variant="filters" product={passProduct} className="mt-4" />}

        <noscript>
          <div className="mt-4 flex justify-end">
            <button type="submit" className={buttonClasses("volt", "sm")}>
              {t.apply}
            </button>
          </div>
        </noscript>
        {(count > 0 || filters.q) && (
          <div className="mt-4 flex justify-end">
            <button
              type="button"
              onClick={() => {
                setQ("");
                onChange(CLEARED, "push");
              }}
              className={buttonClasses("ghost", "sm")}
            >
              <X className="size-4" aria-hidden /> {t.clear}
            </button>
          </div>
        )}
      </div>
    </form>
  );
}
