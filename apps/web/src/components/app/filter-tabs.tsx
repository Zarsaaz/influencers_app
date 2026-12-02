"use client";

import { cn } from "@/lib/cn";
import { useHydrated } from "@/lib/use-hydrated";

/**
 * Segmented filter (status tabs). Buttons with `aria-pressed`; scrolls sideways inside itself on phones.
 * Counts appear after hydration: they often come from a query the app shell already fetched.
 */
export function FilterTabs<T extends string>({
  label,
  value,
  options,
  onChange,
  className,
}: {
  label: string;
  value: T;
  options: { value: T; label: string; count?: number | null; alert?: boolean }[];
  onChange: (value: T) => void;
  className?: string;
}) {
  const hydrated = useHydrated();
  return (
    <div className={cn("max-w-full overflow-x-auto [scrollbar-width:none]", className)}>
      <div role="group" aria-label={label} className="inline-flex rounded-full border-2 border-line bg-surface p-1">
        {options.map((o) => {
          const active = o.value === value;
          return (
            <button
              key={o.value}
              type="button"
              aria-pressed={active}
              onClick={() => onChange(o.value)}
              className={cn(
                "tap-target relative inline-flex h-9 shrink-0 items-center gap-2 whitespace-nowrap rounded-full border-2 px-3 text-sm font-semibold transition-colors duration-150 sm:px-4",
                active ? "border-ink bg-volt text-ink" : "border-transparent text-muted hover:text-fg",
              )}
            >
              {o.label}
              {hydrated && typeof o.count === "number" && (
                <span
                  className={cn(
                    "rounded-full px-1.5 font-mono text-xs tabular-nums",
                    active ? "bg-ink/10" : o.alert && o.count > 0 ? "bg-pink text-ink" : "bg-surface-2",
                  )}
                >
                  {o.count}
                </span>
              )}
            </button>
          );
        })}
      </div>
    </div>
  );
}
