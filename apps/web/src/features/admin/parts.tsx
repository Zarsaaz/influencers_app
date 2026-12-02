"use client";

import {
  Ban,
  BadgeCheck,
  Banknote,
  Check,
  ChevronDown,
  CircleCheck,
  CircleDot,
  CircleQuestionMark,
  CircleX,
  Copy,
  MailCheck,
  MailWarning,
  MailX,
  MessageSquareWarning,
  RefreshCw,
  Search,
  ShieldCheck,
  Store,
  UserRound,
  UserX,
  X,
  type LucideIcon,
} from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import Link from "next/link";
import { useSearchParams } from "next/navigation";
import { useCallback, useEffect, useId, useRef, useState, type ReactNode } from "react";
import { Pager } from "@/components/app/pager";
import { usePrefs } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { fmt } from "@/i18n/format";
import type { ReportStatus, UserRef } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatKarachiDate, formatKarachiTime } from "@/lib/numbers";
import { useLeaveSafeTimeout } from "@/lib/use-leave-safe-timeout";
import { ADMIN_PER_PAGE, useAdminUser } from "./api";

/* ------------------------------------------------------------------ URL state */

type Patch = Record<string, string | number | null | undefined>;

/**
 * Filters live in the URL (shareable, back button works). Reads come from `useSearchParams`; writes go
 * through `history` so filtering never waits on a server render. Any change but a page change goes
 * back to page 1.
 */
export function useUrlParams() {
  const params = useSearchParams();
  const set = useCallback((patch: Patch, history: "push" | "replace" = "replace") => {
    const next = new URLSearchParams(window.location.search);
    if (!("page" in patch)) next.delete("page");
    for (const [key, value] of Object.entries(patch)) {
      if (value === null || value === undefined || value === "" || (key === "page" && Number(value) <= 1)) next.delete(key);
      else next.set(key, String(value));
    }
    const qs = next.toString();
    const url = qs ? `${window.location.pathname}?${qs}` : window.location.pathname;
    if (history === "push") window.history.pushState(null, "", url);
    else window.history.replaceState(null, "", url);
  }, []);
  const get = useCallback((key: string) => params.get(key)?.trim() ?? "", [params]);
  return { get, set };
}

/** `?page=` as a 1-based number (anything odd → 1). */
export function pageOf(raw: string): number {
  const n = Number(raw || "1");
  return Number.isInteger(n) && n >= 1 && n <= 10_000 ? n : 1;
}

/** One of `allowed`, or the fallback (a hand-edited link never turns into a 422). */
export function pick<T extends string>(raw: string, allowed: readonly T[], fallback: T): T {
  return (allowed as readonly string[]).includes(raw) ? (raw as T) : fallback;
}

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;
export function isUuid(value: string): boolean {
  return UUID.test(value);
}

/* ------------------------------------------------------------------ toast */

/** A success line after an admin action: `show(message)`, cleared after 6s or by its close button. */
export function useToast() {
  const [message, setMessage] = useState<string | null>(null);
  useEffect(() => {
    if (!message) return;
    const timer = window.setTimeout(() => setMessage(null), 6000);
    return () => window.clearTimeout(timer);
  }, [message]);
  const node = <Toast message={message} onDismiss={() => setMessage(null)} />;
  return { show: setMessage, node };
}

function Toast({ message, onDismiss }: { message: string | null; onDismiss: () => void }) {
  const t = usePrefs().t.admin.dialogs;
  return (
    <div
      aria-live="polite"
      className="pointer-events-none fixed inset-x-4 bottom-[calc(6.25rem+env(safe-area-inset-bottom))] z-50 flex justify-end lg:bottom-6 lg:left-auto lg:right-8"
    >
      <AnimatePresence>
        {message && (
          <motion.div
            key={message}
            role="status"
            initial={{ opacity: 0, y: 8 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: 8 }}
            transition={{ duration: 0.25, ease: [0.16, 1, 0.3, 1] }}
            className="pointer-events-auto flex max-w-md items-start gap-3 rounded-2xl border-2 border-ink bg-volt py-3 pl-4 pr-2 text-sm font-semibold text-ink shadow-[4px_4px_0_0_var(--pop-shadow)]"
          >
            <CircleCheck className="mt-0.5 size-[18px] shrink-0" aria-hidden />
            <span className="min-w-0 flex-1 leading-relaxed [overflow-wrap:anywhere]">{message}</span>
            <button
              type="button"
              onClick={onDismiss}
              aria-label={t.close}
              className="tap-target relative -my-1 grid size-8 shrink-0 place-items-center rounded-full transition-colors hover:bg-ink/10"
            >
              <X className="size-4" aria-hidden />
            </button>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}

/* ------------------------------------------------------------------ toolbar */

/** Search that commits 350ms after typing stops (or on Enter), so the URL and list don't churn per key. */
export function SearchBox({
  value,
  onCommit,
  label,
  placeholder,
  className,
}: {
  value: string;
  onCommit: (value: string) => void;
  label: string;
  placeholder: string;
  className?: string;
}) {
  const t = usePrefs().t.admin.common;
  const [draft, setDraft] = useState(value);
  const committed = useRef(value);

  // A new URL value (back button, a cleared filter) replaces the draft.
  useEffect(() => {
    if (value !== committed.current) {
      committed.current = value;
      setDraft(value);
    }
  }, [value]);

  // Dropped when the admin opens a result first (see useLeaveSafeTimeout).
  const later = useLeaveSafeTimeout();
  useEffect(() => {
    const next = draft.replace(/\s+/g, " ").trim().slice(0, 100);
    if (next === committed.current) return;
    return later(() => {
      committed.current = next;
      onCommit(next);
    }, 350);
  }, [draft, onCommit, later]);

  return (
    <form
      role="search"
      onSubmit={(e) => {
        e.preventDefault();
        const next = draft.replace(/\s+/g, " ").trim().slice(0, 100);
        committed.current = next;
        onCommit(next);
      }}
      className={cn(
        "flex h-11 min-w-0 items-center gap-2 rounded-full border-2 border-line bg-bg pl-4 pr-1 transition-[border-color,box-shadow] duration-150 focus-within:border-fg focus-within:shadow-[3px_3px_0_0_var(--focus)]",
        className,
      )}
    >
      <Search className="size-4 shrink-0 text-muted" aria-hidden />
      <input
        type="search"
        value={draft}
        onChange={(e) => setDraft(e.target.value)}
        aria-label={label}
        placeholder={placeholder}
        maxLength={100}
        className="h-full min-w-0 flex-1 bg-transparent text-sm outline-none placeholder:text-muted focus-visible:outline-none [&::-webkit-search-cancel-button]:hidden"
      />
      {draft && (
        <button
          type="button"
          onClick={() => {
            setDraft("");
            committed.current = "";
            onCommit("");
          }}
          aria-label={t.clear}
          className="tap-target relative grid size-9 shrink-0 place-items-center rounded-full text-muted transition-colors hover:bg-surface-2 hover:text-fg"
        >
          <X className="size-4" aria-hidden />
        </button>
      )}
    </form>
  );
}

/** Compact native select with its label inside the pill ("Role  All ▾"). */
export function FilterSelect({
  label,
  value,
  options,
  onChange,
}: {
  label: string;
  value: string;
  options: { value: string; label: string }[];
  onChange: (value: string) => void;
}) {
  const id = useId();
  return (
    <div className="relative inline-flex h-11 shrink-0 items-center rounded-full border-2 border-line bg-surface pl-4 text-sm transition-[border-color,box-shadow] duration-150 focus-within:border-fg focus-within:shadow-[3px_3px_0_0_var(--focus)]">
      <label htmlFor={id} className="pr-2 text-muted">
        {label}
      </label>
      <select
        id={id}
        value={value}
        onChange={(e) => onChange(e.target.value)}
        className="h-full cursor-pointer appearance-none bg-transparent pr-9 font-semibold outline-none focus-visible:outline-none [&>option]:bg-surface [&>option]:text-fg"
      >
        {options.map((o) => (
          <option key={o.value} value={o.value}>
            {o.label}
          </option>
        ))}
      </select>
      <ChevronDown className="pointer-events-none absolute right-3 size-4 text-muted" aria-hidden />
    </div>
  );
}

export { FilterTabs } from "@/components/app/filter-tabs";

/**
 * "Deals of Chai Co. ×": a one-user filter (`?user=`), named from their (usually cached) admin record.
 * `label` is a template with `{name}`.
 */
export function UserFilterChip({
  id,
  label,
  clearLabel,
  onClear,
}: {
  id: string;
  label: string;
  clearLabel: string;
  onClear: () => void;
}) {
  const user = useAdminUser(id);
  const name = user.data?.user.display ?? id.slice(0, 8);
  return (
    <span className="inline-flex h-11 items-center gap-1 rounded-full border-2 border-ink bg-lilac pl-4 pr-1 text-sm font-semibold text-ink">
      {fmt(label, { name })}
      <button
        type="button"
        onClick={onClear}
        aria-label={clearLabel}
        className="tap-target relative grid size-9 place-items-center rounded-full transition-colors hover:bg-ink/10"
      >
        <X className="size-4" aria-hidden />
      </button>
    </span>
  );
}

/* ------------------------------------------------------------------ tables */

export const th = "whitespace-nowrap px-3 pb-2.5 pt-1 text-xs font-semibold text-muted";
export const td = "px-3 py-3 align-top";

/**
 * A dense table that scrolls sideways inside its panel when the panel is narrower than the columns
 * (phones), never the page. The scroll area is focusable so keyboard users can scroll it too. Cells
 * keep their side padding (the wrapper pulls them back into line), so row tints have a margin.
 */
export function AdminTable({
  caption,
  head,
  children,
  minWidth = "min-w-[54rem]",
}: {
  caption: string;
  head: ReactNode;
  children: ReactNode;
  minWidth?: string;
}) {
  return (
    <div
      role="region"
      aria-label={caption}
      tabIndex={0}
      className="-mx-5 overflow-x-auto px-2 focus-visible:outline-offset-[-2px] md:-mx-6 md:px-3"
    >
      <table className={cn("w-full text-left text-sm", minWidth)}>
        <caption className="sr-only">{caption}</caption>
        <thead className="border-b-2 border-line">
          <tr>{head}</tr>
        </thead>
        <tbody className="divide-y divide-line">{children}</tbody>
      </table>
    </div>
  );
}

type PageQuery<P> = {
  data: P | undefined;
  isPending: boolean;
  isError: boolean;
  isPlaceholderData: boolean;
  isFetching: boolean;
  refetch: () => unknown;
};

/** Loading, error (with retry), empty, or the rows plus a pager. */
export function PagedBody<P extends { total: number; page: number; per_page: number }>({
  query,
  empty,
  onPage,
  children,
}: {
  query: PageQuery<P>;
  empty: ReactNode;
  onPage: (page: number) => void;
  children: (page: P) => ReactNode;
}) {
  const { t: all } = usePrefs();
  const t = all.admin.common;
  const page = query.data;
  // One polite line that outlives the state changes, so a filter or page change is announced.
  const from = page && page.total > 0 ? (page.page - 1) * (page.per_page || ADMIN_PER_PAGE) + 1 : 0;
  const to = page ? Math.min(page.total, from + (page.per_page || ADMIN_PER_PAGE) - 1) : 0;
  const status = (
    <p className="sr-only" role="status">
      {query.isPending || query.isPlaceholderData
        ? all.common.loading
        : page && page.total > 0
          ? fmt(t.range, { from, to, total: page.total })
          : ""}
    </p>
  );
  if (query.isPending) {
    return (
      <>
        {status}
        <SkeletonRows />
      </>
    );
  }
  if (query.isError || !page) return <LoadError onRetry={() => query.refetch()} />;
  if (page.total === 0) {
    return (
      <>
        {status}
        {empty}
      </>
    );
  }
  return (
    <>
      {status}
      <div
        aria-busy={query.isPlaceholderData}
        className={cn("transition-opacity duration-150", query.isPlaceholderData && "opacity-60")}
      >
        {children(page)}
      </div>
      <Pager
        page={page.page}
        perPage={page.per_page || ADMIN_PER_PAGE}
        total={page.total}
        onPage={onPage}
        labels={{ range: t.range, prev: t.prev, next: t.next, pages: t.pages }}
      />
    </>
  );
}

export function LoadError({ onRetry, title }: { onRetry: () => void; title?: string }) {
  const t = usePrefs().t.admin.common;
  return (
    <Alert
      title={title ?? t.loadError}
      action={
        <button type="button" onClick={onRetry} className={buttonClasses("outline", "sm")}>
          <RefreshCw className="size-4" aria-hidden /> {t.retry}
        </button>
      }
    />
  );
}

export function SkeletonRows({ rows = 5 }: { rows?: number }) {
  return (
    <ul className="divide-y divide-line" aria-hidden>
      {Array.from({ length: rows }, (_, i) => (
        <li key={i} className="flex items-center gap-4 py-3.5 motion-safe:animate-pulse">
          <span className="block h-9 w-9 shrink-0 rounded-full bg-surface-2" />
          <span className="flex-1 space-y-2">
            <span className="block h-3.5 w-1/3 rounded-full bg-surface-2" />
            <span className="block h-3 w-1/5 rounded-full bg-surface-2" />
          </span>
          <span className="hidden h-3.5 w-20 rounded-full bg-surface-2 sm:block" />
          <span className="h-3.5 w-14 rounded-full bg-surface-2" />
        </li>
      ))}
    </ul>
  );
}

/* ------------------------------------------------------------------ cells */

/** Date over time (Asia/Karachi), mono. `inline` puts them on one line. */
export function When({ iso, inline = false }: { iso: string | null | undefined; inline?: boolean }) {
  const t = usePrefs().t.admin.common;
  if (!iso) return <span className="text-muted">{t.never}</span>;
  return inline ? (
    <time dateTime={iso} className="whitespace-nowrap font-mono">
      {formatKarachiDate(iso)}, {formatKarachiTime(iso)}
    </time>
  ) : (
    <time dateTime={iso} className="block">
      <span className="block whitespace-nowrap font-mono">{formatKarachiDate(iso)}</span>
      <span className="block font-mono text-xs text-muted">{formatKarachiTime(iso)}</span>
    </time>
  );
}

/** The first 8 characters of an id (mono) and a copy button for the whole id. */
export function ShortId({ id, className }: { id: string; className?: string }) {
  const t = usePrefs().t.admin.common;
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    if (!copied) return;
    const timer = window.setTimeout(() => setCopied(false), 1500);
    return () => window.clearTimeout(timer);
  }, [copied]);
  return (
    <span className={cn("inline-flex items-center gap-0.5 font-mono text-xs text-muted", className)}>
      <span title={id}>{id.slice(0, 8)}</span>
      <button
        type="button"
        onClick={() => {
          void navigator.clipboard?.writeText(id).then(() => setCopied(true), () => {});
        }}
        aria-label={copied ? t.copied : fmt(t.copyId, { id: id.slice(0, 8) })}
        title={copied ? t.copied : undefined}
        className="tap-target relative grid size-7 place-items-center rounded-full transition-colors hover:bg-surface-2 hover:text-fg"
      >
        {copied ? <Check className="size-3.5" aria-hidden /> : <Copy className="size-3.5" aria-hidden />}
      </button>
      <span className="sr-only" role="status">
        {copied ? t.copied : ""}
      </span>
    </span>
  );
}

export function userHref(id: string): string {
  return `/admin/users/${id}`;
}

/** A party in admin lists: name (to their admin page), then @username or email; suspended and deleted marked. */
export function UserCell({ user, showRole = false }: { user: UserRef; showRole?: boolean }) {
  const t = usePrefs().t.admin.common;
  // Creators' display name is their username: don't repeat it.
  const secondary =
    user.username && user.username !== user.display
      ? `@${user.username}`
      : !user.username && user.email !== user.display
        ? user.email
        : null;
  return (
    <div className="min-w-0">
      <Link
        href={userHref(user.id)}
        className={cn(
          "font-semibold underline-offset-4 hover:underline [overflow-wrap:anywhere]",
          user.deleted && "text-muted line-through decoration-1",
        )}
      >
        {user.deleted ? t.deletedAccount : user.display}
      </Link>
      <span className="flex flex-wrap items-center gap-x-2 text-xs text-muted">
        {showRole && <span>{t.roles[user.role] ?? user.role}</span>}
        {secondary && !user.deleted && <span className="truncate">{secondary}</span>}
        {user.status === "suspended" && <span className="font-semibold text-danger">{t.statuses.suspended}</span>}
      </span>
    </div>
  );
}

/* ------------------------------------------------------------------ chips */

const chip = "inline-flex h-7 items-center gap-1.5 whitespace-nowrap rounded-full border-2 px-2.5 text-xs font-semibold";

function Chip({ icon: Icon, tone, children }: { icon: LucideIcon; tone: string; children: ReactNode }) {
  return (
    <span className={cn(chip, tone)}>
      <Icon className="size-3.5 shrink-0" aria-hidden /> {children}
    </span>
  );
}

const ROLE: Record<string, { icon: LucideIcon; tone: string }> = {
  brand: { icon: Store, tone: "border-ink bg-chai text-ink" },
  creator: { icon: UserRound, tone: "border-ink bg-lilac text-ink" },
  admin: { icon: ShieldCheck, tone: "border-ink bg-cream text-ink" },
};

export function RoleChip({ role }: { role: string }) {
  const t = usePrefs().t.admin.common;
  const r = ROLE[role] ?? { icon: UserRound, tone: "border-line text-fg" };
  return (
    <Chip icon={r.icon} tone={r.tone}>
      {t.roles[role] ?? role}
    </Chip>
  );
}

/** Suspended is loud (pink); active is quiet, since it's the normal case. */
export function AccountStatusChip({ status, deleted = false }: { status: string; deleted?: boolean }) {
  const t = usePrefs().t.admin.common;
  if (deleted) return <Chip icon={UserX} tone="border-line text-muted">{t.deletedAccount}</Chip>;
  if (status === "suspended") return <Chip icon={Ban} tone="border-ink bg-pink text-ink">{t.statuses.suspended}</Chip>;
  return <Chip icon={CircleCheck} tone="border-line text-muted">{t.statuses.active ?? status}</Chip>;
}

/**
 * Two different "verified"s, never to be mixed up (owner feedback):
 * - the brand badge (`verified_brand`), which an admin gives after checking the business;
 * - the email (`email_verified_at`), which the user confirms from our link; admins can't set it.
 * Each chip names its subject ("Badge: …", "Email: …") and carries its own icon.
 */
export function BadgeChip({ verified }: { verified: boolean }) {
  const t = usePrefs().t.admin.common;
  return verified ? (
    <Chip icon={BadgeCheck} tone="border-ink bg-volt text-ink">{t.badgeChip.verified}</Chip>
  ) : (
    <Chip icon={CircleDot} tone="border-line border-dashed text-muted">{t.badgeChip.unverified}</Chip>
  );
}

export function EmailChip({ verified }: { verified: boolean }) {
  const t = usePrefs().t.admin.common;
  return verified ? (
    <Chip icon={MailCheck} tone="border-line text-fg">{t.emailChip.verified}</Chip>
  ) : (
    <Chip icon={MailX} tone="border-danger text-danger">{t.emailChip.unverified}</Chip>
  );
}

const REPORT_STATUS: Record<ReportStatus, { icon: LucideIcon; tone: string }> = {
  open: { icon: CircleDot, tone: "border-ink bg-chai text-ink" },
  resolved: { icon: CircleCheck, tone: "border-ink bg-volt text-ink" },
  dismissed: { icon: CircleX, tone: "border-line text-muted" },
};

export function ReportStatusChip({ status }: { status: ReportStatus }) {
  const t = usePrefs().t.admin.reports;
  const s = REPORT_STATUS[status] ?? REPORT_STATUS.open;
  return (
    <Chip icon={s.icon} tone={s.tone}>
      {t.statuses[status] ?? status}
    </Chip>
  );
}

const REASON_ICON: Record<string, LucideIcon> = {
  fake_followers: UserX,
  non_payment: Banknote,
  harassment: MessageSquareWarning,
  spam: MailWarning,
  other: CircleQuestionMark,
};

export function ReasonChip({ reason }: { reason: string }) {
  const t = usePrefs().t.report;
  return (
    <Chip icon={REASON_ICON[reason] ?? CircleQuestionMark} tone="border-line bg-surface-2 text-fg">
      {t.reasons[reason] ?? reason}
    </Chip>
  );
}
