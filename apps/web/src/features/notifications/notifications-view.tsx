"use client";

import {
  AlarmClock,
  BadgeCheck,
  Ban,
  Banknote,
  BellRing,
  BookmarkCheck,
  CalendarClock,
  Check,
  CheckCheck,
  CircleCheck,
  CircleX,
  Clock,
  FileText,
  Flag,
  Gavel,
  Handshake,
  Inbox,
  LoaderCircle,
  MessageSquare,
  PencilLine,
  ReceiptText,
  RefreshCw,
  Send,
  ShieldCheck,
  Star,
  Undo2,
  type LucideIcon,
} from "lucide-react";
import Link from "next/link";
import { useRef, useState, type KeyboardEvent } from "react";
import { useMe } from "@/components/app/me-context";
import { EmptyState, PageHeader } from "@/components/app/page-parts";
import { Pager } from "@/components/app/pager";
import { usePrefs } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import type { Notification, NotificationPage } from "@/lib/api/types";
import { roleHome, safeNext } from "@/lib/auth/routes";
import { cn } from "@/lib/cn";
import { formatKarachiDate, formatRelative } from "@/lib/numbers";
import { useHydrated } from "@/lib/use-hydrated";
import { useNow } from "@/lib/use-now";
import { NOTIFICATIONS_PER_PAGE, useMarkRead, useNotifications, useUnreadCount, type NotificationFilter } from "./api";
import { PLATFORM_MESSAGE_LOOK } from "./constants";
import { notificationText, platformMessage } from "./localize";

const KIND_ICON: Record<string, LucideIcon> = {
  offer_received: Inbox,
  offer_accepted: CircleCheck,
  offer_declined: CircleX,
  offer_expired: Clock,
  offer_withdrawn: Undo2,
  deal_cancelled: Ban,
  new_message: MessageSquare,
  order_paid: ReceiptText,
  pass_expiring: CalendarClock,
  deliverable_submitted: Send,
  revision_requested: PencilLine,
  deliverable_approved: BadgeCheck,
  payment_marked: Banknote,
  payment_late: AlarmClock,
  payment_reminder_sent: BellRing,
  deal_completed: Handshake,
  review_received: Star,
  deal_disputed: Flag,
  application_received: FileText,
  application_shortlisted: BookmarkCheck,
  application_rejected: CircleX,
  report_resolved: ShieldCheck,
  report_dismissed: ShieldCheck,
  brand_verified: BadgeCheck,
  dispute_resolved_completed: Gavel,
  dispute_resolved_cancelled: Gavel,
};


const FILTERS: NotificationFilter[] = ["all", "unread"];

/** /notifications (SPEC §9, §12): everything, or unread only; mark one or all read; each links to its deal. */
export function NotificationsView({ initialPage }: { initialPage: NotificationPage | null }) {
  const me = useMe();
  const { t: all, lang } = usePrefs();
  const t = all.notif;
  const [filter, setFilter] = useState<NotificationFilter>("all");
  const [page, setPage] = useState(1);
  const list = useNotifications(filter, page, initialPage);
  const unread = useUnreadCount();
  const mark = useMarkRead();
  /** What the last "mark read" did, for screen readers (the button that was pressed may be gone). */
  const [marked, setMarked] = useState<"one" | "all" | null>(null);
  const now = useNow(60_000);
  const refs = useRef<Partial<Record<NotificationFilter, HTMLButtonElement | null>>>({});
  // The bell already holds this count when the page hydrates: start from the server's view.
  const hydrated = useHydrated();
  const unreadCount = hydrated ? (unread.data?.count ?? 0) : 0;
  const data = list.data;

  function pick(next: NotificationFilter) {
    setFilter(next);
    setPage(1);
  }

  function onKeyDown(e: KeyboardEvent<HTMLDivElement>) {
    if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(e.key)) return;
    e.preventDefault();
    const next = filter === "all" ? "unread" : "all";
    pick(next);
    refs.current[next]?.focus();
  }

  return (
    // An inbox: full width, each message's text kept to a reading measure and its time in a right column.
    <div>
      <PageHeader
        title={t.title}
        sub={t.sub}
        actions={
          // aria-disabled, not disabled: the button keeps focus once everything is read.
          <button
            type="button"
            onClick={() => {
              if (unreadCount === 0 || mark.isPending) return;
              mark.mutate({ all: true }, { onSuccess: () => setMarked("all") });
            }}
            aria-disabled={unreadCount === 0 || mark.isPending}
            className={buttonClasses("outline", "sm", "aria-disabled:cursor-not-allowed aria-disabled:opacity-60")}
          >
            {mark.isPending ? <LoaderCircle className="size-4 animate-spin" aria-hidden /> : <CheckCheck className="size-4" aria-hidden />}
            {mark.isPending ? t.marking : t.markAll}
          </button>
        }
      />

      <div
        role="tablist"
        aria-label={t.filterLabel}
        onKeyDown={onKeyDown}
        className="inline-flex rounded-full border-2 border-line bg-surface p-1"
      >
        {FILTERS.map((id) => (
          <button
            key={id}
            ref={(el) => {
              refs.current[id] = el;
            }}
            id={`notif-tab-${id}`}
            type="button"
            role="tab"
            aria-selected={filter === id}
            aria-controls="notif-panel"
            tabIndex={filter === id ? 0 : -1}
            onClick={() => pick(id)}
            className={cn(
              "tap-target relative inline-flex h-9 items-center gap-2 rounded-full border-2 px-4 text-sm font-semibold transition-colors duration-150",
              filter === id ? "border-ink bg-volt text-ink" : "border-transparent text-muted hover:text-fg",
            )}
          >
            {id === "all" ? t.all : t.unread}
            {id === "unread" && unreadCount > 0 && (
              <span
                className={cn(
                  "grid h-5 min-w-5 place-items-center rounded-full px-1.5 font-mono text-[11px] font-bold",
                  filter === id ? "bg-ink text-volt" : "bg-surface-2 text-fg",
                )}
              >
                {unreadCount > 99 ? "99+" : unreadCount}
              </span>
            )}
          </button>
        ))}
      </div>

      <section
        id="notif-panel"
        role="tabpanel"
        aria-labelledby={`notif-tab-${filter}`}
        className="box @container mt-4 rounded-3xl p-3 md:p-4"
      >
        {list.isPending ? (
          <Skeleton />
        ) : list.isError || !data ? (
          <div className="p-2">
            <Alert
              title={t.error}
              action={
                <button type="button" onClick={() => list.refetch()} className={buttonClasses("outline", "sm")}>
                  <RefreshCw className="size-4" aria-hidden /> {all.common.retry}
                </button>
              }
            />
          </div>
        ) : data.items.length === 0 ? (
          <div className="p-2">
            {filter === "unread" ? (
              <EmptyState
                icon={<CheckCheck />}
                title={t.emptyUnreadTitle}
                body={t.emptyUnreadBody}
                action={
                  <button type="button" onClick={() => pick("all")} className={buttonClasses("outline", "sm")}>
                    {t.all}
                  </button>
                }
              />
            ) : (
              <EmptyState
                icon={<BellRing />}
                title={t.emptyTitle}
                body={t.emptyBody}
                action={
                  <Link href={roleHome(me.user.role)} className={buttonClasses("outline", "sm")}>
                    {t.emptyCta}
                  </Link>
                }
              />
            )}
          </div>
        ) : (
          <>
            <ul className={cn("space-y-1 transition-opacity duration-150", list.isPlaceholderData && "opacity-60")}>
              {data.items.map((n) => (
                <Row
                  key={n.id}
                  n={n}
                  text={notificationText(n, lang, me.user.role, all)}
                  platform={platformMessage(n, all)}
                  when={now === null ? formatKarachiDate(n.created_at) : formatRelative(n.created_at, all.relative, now)}
                  onRead={() => mark.mutate({ ids: [n.id] }, { onSuccess: () => setMarked("one") })}
                />
              ))}
            </ul>
            <div className="px-2">
              <Pager
                page={data.page}
                perPage={data.per_page || NOTIFICATIONS_PER_PAGE}
                total={data.total}
                onPage={setPage}
                labels={{ range: all.dealList.range, prev: all.dealList.prev, next: all.dealList.next, pages: all.dealList.pages }}
              />
            </div>
          </>
        )}
      </section>
      <p className="sr-only" role="status">
        {marked === "all" ? t.markedAll : marked === "one" ? t.markedOne : ""}
      </p>
    </div>
  );
}

function Row({
  n,
  text: { title: heading, body },
  when,
  onRead,
  platform,
}: {
  n: Notification;
  text: { title: string; body: string };
  when: string;
  onRead: () => void;
  /** Set for a message from the platform team: its seriousness and label. */
  platform: ReturnType<typeof platformMessage>;
}) {
  const t = usePrefs().t.notif;
  const unread = !n.read_at;
  const look = platform ? PLATFORM_MESSAGE_LOOK[platform.kind] : null;
  const Icon = look?.icon ?? KIND_ICON[n.kind] ?? BellRing;
  const href = n.link ? safeNext(n.link) : null;

  const text = (
    <>
      <span className="block min-w-0 flex-1">
        {platform && look ? (
          // Who sent it and how serious it is (in the reader's language), on the title's line; the
          // subject and words are the team's own.
          <span className="flex max-w-[75ch] flex-wrap items-center gap-x-2 gap-y-1">
            <span
              className={cn(
                "inline-flex h-6 shrink-0 items-center gap-1.5 rounded-full border-2 border-ink px-2 text-xs font-bold text-ink",
                look.fill,
              )}
            >
              <look.icon className="size-3.5" aria-hidden />
              {platform.label}
            </span>
            <span className={cn("min-w-0 leading-snug", unread ? "font-bold" : "font-semibold text-muted")}>{heading}</span>
          </span>
        ) : (
          <span className={cn("block max-w-[75ch] leading-snug", unread ? "font-bold" : "font-semibold text-muted")}>{heading}</span>
        )}
        {body && (
          <span
            className={cn(
              "mt-0.5 block max-w-[75ch] text-sm leading-relaxed text-muted [overflow-wrap:anywhere]",
              platform && "whitespace-pre-line",
            )}
          >
            {body}
          </span>
        )}
      </span>
      <span className="mt-1 block shrink-0 font-mono text-xs text-muted @3xl:mt-1 @3xl:w-32 @3xl:text-right">{when}</span>
    </>
  );
  const line = "flex flex-col @3xl:flex-row @3xl:items-start @3xl:gap-6";

  return (
    <li
      className={cn(
        "relative flex items-start gap-3 rounded-2xl border-2 p-3 transition-colors duration-150",
        unread ? "border-line bg-bg" : "border-transparent",
        // The team's warnings stay marked after they are read.
        look?.row,
        platform && platform.kind !== "info" && "border-ink",
        href && "hover:border-fg",
        "has-[a:focus-visible]:outline has-[a:focus-visible]:outline-[3px] has-[a:focus-visible]:outline-offset-2 has-[a:focus-visible]:outline-[var(--focus)]",
      )}
    >
      <span
        aria-hidden
        className={cn(
          "relative grid size-10 shrink-0 place-items-center rounded-full",
          look
            ? cn("border-2 border-ink text-ink", look.fill)
            : unread
              ? "border-2 border-ink bg-lilac text-ink"
              : "bg-surface-2 text-muted",
        )}
      >
        <Icon className="size-[18px]" />
        {unread && <span className="absolute -right-0.5 -top-0.5 size-3 rounded-full border-2 border-ink bg-pink" />}
      </span>
      <div className="min-w-0 flex-1">
        {unread && <span className="sr-only">{t.unreadDot}: </span>}
        {href ? (
          <Link
            href={href}
            onClick={() => {
              if (unread) onRead();
            }}
            className={cn(line, "outline-none after:absolute after:inset-0 after:rounded-2xl after:content-[''] focus-visible:outline-none")}
          >
            {text}
          </Link>
        ) : (
          <div className={line}>{text}</div>
        )}
      </div>
      {unread && (
        <button
          type="button"
          onClick={(e) => {
            // This button goes away once the row is read: keep focus in the row (its link, if any).
            e.currentTarget.closest("li")?.querySelector<HTMLElement>("a")?.focus();
            onRead();
          }}
          aria-label={`${t.markRead}: ${heading}`}
          title={t.markRead}
          className="tap-target relative z-10 grid size-10 shrink-0 place-items-center rounded-full text-muted transition-colors hover:bg-surface-2 hover:text-fg"
        >
          <Check className="size-[18px]" aria-hidden />
        </button>
      )}
    </li>
  );
}

function Skeleton() {
  return (
    <ul className="space-y-1" aria-hidden>
      {[0, 1, 2, 3].map((i) => (
        <li key={i} className="flex items-start gap-3 p-3 motion-safe:animate-pulse">
          <span className="size-10 shrink-0 rounded-full bg-surface-2" />
          <span className="flex-1 space-y-2 pt-1">
            <span className="block h-4 w-1/2 rounded-full bg-surface-2" />
            <span className="block h-3 w-5/6 rounded-full bg-surface-2" />
            <span className="block h-3 w-16 rounded-full bg-surface-2" />
          </span>
        </li>
      ))}
    </ul>
  );
}
