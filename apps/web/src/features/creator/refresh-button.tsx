"use client";

import { LoaderCircle, RefreshCw } from "lucide-react";
import { useCopy } from "@/components/providers";
import { buttonClasses, type ButtonVariant } from "@/components/ui/button";
import { fmt } from "@/i18n/format";
import { ApiError } from "@/lib/api/client";
import { hasCode, problemMessage } from "@/lib/api/problem";
import { cn } from "@/lib/cn";
import { useRefreshInstagram } from "./api";

type RefreshCopy = ReturnType<typeof useCopy>["refresh"];

/** "You can do it again in 9 min", from the 429's Retry-After. */
function rateLimitMessage(error: unknown, t: RefreshCopy): string {
  const seconds = error instanceof ApiError ? error.retryAfter : null;
  if (!seconds) return t.rateLimitedSoon;
  const time = seconds < 60 ? fmt(t.seconds, { n: seconds }) : fmt(t.minutes, { n: Math.ceil(seconds / 60) });
  return fmt(t.rateLimited, { time });
}

/**
 * `POST /me/instagram/refresh`. Shows its own status line underneath (polite live region), including
 * the friendly 429 message with the wait time.
 */
export function RefreshButton({
  variant = "outline",
  className,
  align = "start",
}: {
  variant?: ButtonVariant;
  className?: string;
  align?: "start" | "end";
}) {
  const all = useCopy();
  const t = all.refresh;
  const refresh = useRefreshInstagram();

  const status = refresh.isSuccess
    ? t.done
    : refresh.isError
      ? hasCode(refresh.error, "rate_limited")
        ? rateLimitMessage(refresh.error, t)
        : problemMessage(refresh.error, all)
      : null;

  return (
    <div className={cn("flex flex-col gap-2", align === "end" ? "items-start @lg:items-end" : "items-start", className)}>
      <button
        type="button"
        onClick={() => refresh.mutate()}
        disabled={refresh.isPending}
        aria-busy={refresh.isPending}
        className={buttonClasses(variant, "sm")}
      >
        {refresh.isPending ? (
          <LoaderCircle className="size-4 animate-spin" aria-hidden />
        ) : (
          <RefreshCw className="size-4" aria-hidden />
        )}
        {refresh.isPending ? t.pending : t.idle}
      </button>
      <p aria-live="polite" className={cn("max-w-xs text-sm", refresh.isError ? "font-medium text-danger" : "text-muted", align === "end" && "@lg:text-right")}>
        {status}
      </p>
    </div>
  );
}
