"use client";

import { Layers, LayoutGrid } from "lucide-react";
import { useSearchParams } from "next/navigation";
import { useCallback, useEffect, useMemo, useState, useSyncExternalStore } from "react";
import { useMe } from "@/components/app/me-context";
import { PageHeader } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { useOptions } from "@/features/creator/api";
import type { CreatorPage, Options } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { activeBrandPass, brandPassProduct } from "./api";
import { BrandDeck } from "./brand-deck";
import { FilterBar, type FilterChange } from "./filter-bar";
import { filtersToParams, GRID_PER_PAGE, LAST_SEARCH_KEY, parseFilters, toQuery } from "./filters";
import { ResultsGrid } from "./results-grid";

type Mode = "grid" | "swipe";

// The grid/swipe choice is a per-viewer convenience kept in localStorage. useSyncExternalStore renders
// the grid on the server and swaps after hydration; an in-memory copy covers blocked storage.
const MODE_KEY = "dp.discover.mode";
const MODE_EVENT = "dp:discover-mode";
let memoryMode: Mode | null = null;

function readMode(): Mode {
  if (memoryMode) return memoryMode;
  try {
    return localStorage.getItem(MODE_KEY) === "swipe" ? "swipe" : "grid";
  } catch {
    return "grid";
  }
}

function subscribeMode(onChange: () => void) {
  window.addEventListener(MODE_EVENT, onChange);
  window.addEventListener("storage", onChange);
  return () => {
    window.removeEventListener(MODE_EVENT, onChange);
    window.removeEventListener("storage", onChange);
  };
}

function writeMode(mode: Mode) {
  memoryMode = mode;
  try {
    localStorage.setItem(MODE_KEY, mode);
  } catch {
    // Storage blocked: the choice lasts for this visit only.
  }
  window.dispatchEvent(new Event(MODE_EVENT));
}

function useDiscoverMode(): [Mode, (mode: Mode) => void] {
  const mode = useSyncExternalStore(subscribeMode, readMode, () => "grid" as const);
  return [mode, writeMode];
}

export type InitialResults = {
  /** `JSON.stringify` of the grid query the server fetched for. */
  queryKey: string;
  status: "ok" | "pass-required" | "unavailable";
  page?: CreatorPage;
};

/**
 * /brand/discover (SPEC §12): filters synced to the URL, then a grid or the swipe deck. The URL is
 * the single source of truth; changes go through `history.pushState`, which Next keeps in step with
 * `useSearchParams`, so filtering never waits on a server render.
 */
export function DiscoverView({ initialOptions, initial }: { initialOptions: Options | null; initial: InitialResults }) {
  const me = useMe();
  const t = usePrefs().t.discover;
  const options = useOptions(initialOptions);
  const params = useSearchParams();
  const filters = useMemo(() => parseFilters((k) => params.get(k)), [params]);
  const hasPass = Boolean(activeBrandPass(me));
  const passProduct = brandPassProduct(options.data);
  const [mode, setMode] = useDiscoverMode();
  // Picking "Swipe" by hand moves focus to the deck, so the arrow keys drive cards, not the toggle.
  const [pickedByHand, setPickedByHand] = useState(false);
  const pickMode = useCallback(
    (next: Mode) => {
      setPickedByHand(true);
      setMode(next);
    },
    [setMode],
  );

  const onChange = useCallback<FilterChange>((patch, history) => {
    // A late call after the page was left must not rewrite another page's URL.
    if (window.location.pathname !== "/brand/discover") return;
    const live = new URLSearchParams(window.location.search);
    const next = { ...parseFilters((k) => live.get(k)), page: 1, ...patch };
    const qs = filtersToParams(next).toString();
    const url = qs ? `/brand/discover?${qs}` : "/brand/discover";
    if (history === "push") window.history.pushState(null, "", url);
    else window.history.replaceState(null, "", url);
  }, []);

  // "Back to Discover" on a creator profile returns to this exact search.
  useEffect(() => {
    try {
      sessionStorage.setItem(LAST_SEARCH_KEY, filtersToParams(filters).toString());
    } catch {
      // Storage blocked: the back link goes to plain /brand/discover.
    }
  }, [filters]);

  const gridKey = JSON.stringify(toQuery(filters, GRID_PER_PAGE));
  const initialGrid =
    initial.queryKey !== gridKey
      ? undefined
      : initial.status === "ok"
        ? { page: initial.page }
        : initial.status === "pass-required"
          ? { passRequired: true }
          : undefined;

  return (
    <>
      <PageHeader title={t.title} sub={t.sub} actions={<ModeToggle mode={mode} onChange={pickMode} />} />

      <FilterBar
        filters={filters}
        onChange={onChange}
        hasPass={hasPass}
        options={options.data}
        passProduct={passProduct}
        folded={mode === "swipe"}
      />

      {mode === "grid" ? (
        <ResultsGrid
          filters={filters}
          onChange={onChange}
          hasPass={hasPass}
          options={options.data}
          passProduct={passProduct}
          initial={initialGrid}
        />
      ) : (
        <BrandDeck
          filters={filters}
          onChange={onChange}
          onGrid={() => setMode("grid")}
          autoFocus={pickedByHand}
          options={options.data}
          passProduct={passProduct}
        />
      )}
    </>
  );
}

/** Grid / Swipe as a two-option radio group (arrow keys move between them). */
function ModeToggle({ mode, onChange }: { mode: Mode; onChange: (mode: Mode) => void }) {
  const t = usePrefs().t.discover;
  const modes = [
    { value: "grid" as const, label: t.modeGrid, icon: LayoutGrid },
    { value: "swipe" as const, label: t.modeSwipe, icon: Layers },
  ];
  return (
    <fieldset className="inline-flex rounded-full border-2 border-line bg-surface p-1">
      <legend className="sr-only">{t.modeLabel}</legend>
      {modes.map(({ value, label, icon: Icon }) => (
        <label
          key={value}
          className={cn(
            "tap-target relative inline-flex h-10 cursor-pointer select-none items-center gap-2 rounded-full border-2 border-transparent px-4 text-sm font-semibold transition-colors duration-150",
            "has-[:checked]:border-ink has-[:checked]:bg-volt has-[:checked]:text-ink",
            "has-[:focus-visible]:outline has-[:focus-visible]:outline-[3px] has-[:focus-visible]:outline-offset-2 has-[:focus-visible]:outline-[var(--focus)]",
            mode !== value && "text-muted hover:text-fg",
          )}
        >
          <input
            type="radio"
            name="discover-mode"
            value={value}
            checked={mode === value}
            onChange={() => onChange(value)}
            className="sr-only"
          />
          <Icon className="size-4" aria-hidden /> {label}
        </label>
      ))}
    </fieldset>
  );
}
