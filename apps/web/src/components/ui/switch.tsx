"use client";

import { useId, type ReactNode } from "react";
import { cn } from "@/lib/cn";

/**
 * On/off switch: a real checkbox with role="switch", so it's keyboard and screen-reader native.
 * The whole row (label + description) is the tap target.
 */
export function Switch({
  label,
  description,
  checked,
  onChange,
  name,
  className,
}: {
  label: string;
  description?: ReactNode;
  checked: boolean;
  onChange: (checked: boolean) => void;
  name?: string;
  className?: string;
}) {
  const id = useId();
  return (
    <label
      htmlFor={id}
      className={cn(
        "flex min-h-12 cursor-pointer items-center justify-between gap-4 rounded-2xl border-2 border-line bg-bg px-4 py-3",
        "has-[:focus-visible]:border-fg has-[:focus-visible]:shadow-[3px_3px_0_0_var(--focus)]",
        className,
      )}
    >
      <span className="min-w-0">
        <span className="block font-semibold">{label}</span>
        {description && (
          <span id={`${id}-desc`} className="mt-0.5 block text-sm leading-relaxed text-muted">
            {description}
          </span>
        )}
      </span>
      <input
        id={id}
        name={name}
        type="checkbox"
        role="switch"
        checked={checked}
        onChange={(e) => onChange(e.target.checked)}
        aria-describedby={description ? `${id}-desc` : undefined}
        className="peer sr-only"
      />
      <span
        aria-hidden
        className={cn(
          "relative h-8 w-14 shrink-0 rounded-full border-2 border-ink transition-colors duration-200",
          checked ? "bg-volt" : "bg-surface-2",
        )}
      >
        <span
          className={cn(
            "absolute top-0.5 size-6 rounded-full border-2 border-ink bg-cream transition-[left] duration-200 ease-[cubic-bezier(0.16,1,0.3,1)]",
            checked ? "left-[calc(100%-1.625rem)]" : "left-0.5",
          )}
        />
      </span>
    </label>
  );
}
