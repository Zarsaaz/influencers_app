"use client";

import { ArrowDown, Lock, MessagesSquare, RefreshCw, SendHorizontal } from "lucide-react";
import { Fragment, useLayoutEffect, useRef, useState, type FormEvent, type KeyboardEvent } from "react";
import { useMe } from "@/components/app/me-context";
import { usePrefs } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";
import { fmt } from "@/i18n/format";
import { problemMessage } from "@/lib/api/problem";
import type { Deal, Message } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { karachiToday, addDays } from "@/lib/dates";
import { formatDay, formatKarachiTime } from "@/lib/numbers";
import { useMessages, useSendMessage, type ChatMessage } from "./api";

const MAX_BODY = 2000;
/** Within this many pixels of the bottom counts as "reading the latest". */
const STICK_PX = 72;

const KARACHI_DAY = new Intl.DateTimeFormat("en-CA", {
  timeZone: "Asia/Karachi",
  year: "numeric",
  month: "2-digit",
  day: "2-digit",
});

function dayOf(iso: string): string {
  const at = Date.parse(iso);
  return Number.isNaN(at) ? "" : KARACHI_DAY.format(at);
}

/**
 * The deal room chat (SPEC §4, §12). Closed until the creator accepts; read-only after completed,
 * cancelled or disputed. While open it polls every 4s (only with the tab visible). Sending is
 * optimistic and rolls back on error; the list follows new messages unless the reader has scrolled
 * up, in which case a "New messages" button appears instead.
 */
export function DealChat({
  deal,
  initialMessages = null,
  className,
}: {
  deal: Deal;
  /** Server-rendered messages, so the first paint shows the conversation instead of a skeleton. */
  initialMessages?: Message[] | null;
  className?: string;
}) {
  const { t: all } = usePrefs();
  const t = all.chat;
  const { open, read_only: readOnly } = deal.chat;

  return (
    <section aria-labelledby="chat-title" className={cn("box flex flex-col rounded-3xl", className)}>
      <div className="flex items-center justify-between gap-3 border-b-[length:var(--box-border)] border-line px-5 py-4 md:px-6">
        <h2 id="chat-title" className="flex items-center gap-2 font-display text-lg font-bold tracking-tight">
          <MessagesSquare className="size-5 text-accent-text" aria-hidden /> {t.title}
        </h2>
        {open && readOnly && <Lock className="size-4 text-muted" aria-hidden />}
      </div>
      {open ? (
        <OpenChat deal={deal} readOnly={readOnly} initialMessages={initialMessages} />
      ) : (
        <div className="flex flex-1 flex-col items-center justify-center gap-3 px-6 py-10 text-center">
          <span className="grid size-12 place-items-center rounded-full bg-surface-2 text-accent-text" aria-hidden>
            <Lock className="size-6" />
          </span>
          <p className="max-w-[36ch] text-sm leading-relaxed text-muted">
            {deal.status !== "offered" || deal.allowed_actions.length === 0
              ? t.closedNever
              : deal.viewer_role === "brand"
                ? t.closedBrand
                : t.closedCreator}
          </p>
        </div>
      )}
    </section>
  );
}

function OpenChat({
  deal,
  readOnly,
  initialMessages,
}: {
  deal: Deal;
  readOnly: boolean;
  initialMessages: Message[] | null;
}) {
  const me = useMe();
  const { t: all } = usePrefs();
  const t = all.chat;
  const messages = useMessages(deal.id, true, !readOnly, initialMessages);
  const send = useSendMessage(deal.id, { sender_id: me.user.id, sender_role: deal.viewer_role });
  const listRef = useRef<HTMLDivElement>(null);
  const [atBottom, setAtBottom] = useState(true);
  /** The newest message the reader has had on screen at the bottom of the list. */
  const [seenId, setSeenId] = useState<string | undefined>(undefined);
  const [draft, setDraft] = useState("");
  const [sendError, setSendError] = useState<string | null>(null);
  const data = messages.data;
  const items = data ?? [];
  const lastId = items[items.length - 1]?.id;
  const prevLast = useRef<string | undefined>(undefined);
  const forceScroll = useRef(true);
  const unseen = !atBottom && lastId !== undefined && lastId !== seenId;

  function onScroll() {
    const el = listRef.current;
    if (!el) return;
    const bottom = el.scrollHeight - el.scrollTop - el.clientHeight < STICK_PX;
    setAtBottom(bottom);
    if (bottom) setSeenId(lastId);
  }

  function scrollToBottom(smooth: boolean) {
    const el = listRef.current;
    if (!el) return;
    const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    el.scrollTo({ top: el.scrollHeight, behavior: smooth && !reduce ? "smooth" : "auto" });
  }

  // Follow new messages when the reader is at the bottom (or just sent one); otherwise the
  // "New messages" button shows (derived from `seenId`).
  useLayoutEffect(() => {
    if (!lastId || lastId === prevLast.current) return;
    const first = prevLast.current === undefined;
    prevLast.current = lastId;
    const last = data?.[data.length - 1];
    if (first || forceScroll.current || atBottom || last?.sender_id === me.user.id) {
      scrollToBottom(!first);
      forceScroll.current = false;
    }
  }, [lastId, data, atBottom, me.user.id]);

  function submit(event?: FormEvent) {
    event?.preventDefault();
    const body = draft.trim();
    if (!body) return;
    if (body.length > MAX_BODY) {
      setSendError(fmt(t.tooLong, { max: MAX_BODY.toLocaleString("en-PK") }));
      return;
    }
    setSendError(null);
    setDraft("");
    forceScroll.current = true;
    send.mutate(body, {
      onError: (error) => {
        // Give the text back so nothing typed is lost.
        setDraft((current) => (current ? current : body));
        setSendError(fmt(t.notSent, { reason: problemMessage(error, all) }));
      },
    });
  }

  function onKeyDown(event: KeyboardEvent<HTMLTextAreaElement>) {
    if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) {
      event.preventDefault();
      submit();
    }
  }

  const today = karachiToday();
  const yesterday = addDays(today, -1);
  const dayLabel = (day: string) => (day === today ? t.today : day === yesterday ? t.yesterday : formatDay(day, true));
  const length = draft.trim().length;

  return (
    <>
      <div className="relative min-h-0 flex-1">
        <div
          ref={listRef}
          onScroll={onScroll}
          role="log"
          aria-label={t.log}
          // Focusable, so keyboard users can scroll the history (Safari doesn't focus scroll areas itself).
          tabIndex={0}
          className="h-full max-h-[28rem] min-h-64 overflow-y-auto overscroll-contain px-4 py-4 focus-visible:outline-offset-[-3px] md:px-5 xl:max-h-none"
        >
          {messages.isPending ? (
            <ChatSkeleton />
          ) : messages.isError && !messages.data ? (
            <div className="flex h-full flex-col items-center justify-center gap-3 py-8 text-center">
              <p className="text-sm text-muted">{t.loadError}</p>
              <button type="button" onClick={() => messages.refetch()} className={buttonClasses("outline", "sm")}>
                <RefreshCw className="size-4" aria-hidden /> {all.common.retry}
              </button>
            </div>
          ) : items.length === 0 ? (
            <p className="flex h-full min-h-56 items-center justify-center px-4 text-center text-sm leading-relaxed text-muted">
              {readOnly ? t.readOnly : t.empty}
            </p>
          ) : (
            <ol className="space-y-1.5">
              {items.map((m, i) => {
                const day = dayOf(m.created_at);
                const prev = items[i - 1];
                const newDay = !prev || dayOf(prev.created_at) !== day;
                const grouped = !newDay && prev?.sender_id === m.sender_id;
                return (
                  <Fragment key={m.id}>
                    {newDay && (
                      <li className="flex justify-center py-2">
                        <span className="rounded-full bg-surface-2 px-3 py-1 text-xs font-semibold text-muted">{dayLabel(day)}</span>
                      </li>
                    )}
                    <Bubble message={m} mine={m.sender_id === me.user.id} grouped={grouped} />
                  </Fragment>
                );
              })}
            </ol>
          )}
        </div>
        {unseen && (
          <button
            type="button"
            onClick={() => scrollToBottom(true)}
            className="tap-target absolute bottom-3 left-1/2 inline-flex h-9 -translate-x-1/2 items-center gap-1.5 rounded-full border-2 border-ink bg-volt px-3.5 text-sm font-semibold text-ink shadow-[3px_3px_0_0_var(--pop-shadow)]"
          >
            <ArrowDown className="size-4" aria-hidden /> {t.newMessages}
          </button>
        )}
      </div>

      {readOnly ? (
        items.length > 0 && (
          <p className="flex items-start gap-2 border-t-[length:var(--box-border)] border-line px-5 py-4 text-sm leading-relaxed text-muted md:px-6">
            <Lock className="mt-0.5 size-4 shrink-0" aria-hidden /> {t.readOnly}
          </p>
        )
      ) : (
        <form onSubmit={submit} className="border-t-[length:var(--box-border)] border-line p-3 md:p-4">
          <div
            className={cn(
              "flex items-end gap-2 rounded-2xl border-2 bg-bg p-1.5 pl-3 transition-[border-color,box-shadow] duration-150",
              "focus-within:border-fg focus-within:shadow-[3px_3px_0_0_var(--focus)]",
              sendError ? "border-danger" : "border-line",
            )}
          >
            <label htmlFor="chat-input" className="sr-only">
              {t.label}
            </label>
            <textarea
              id="chat-input"
              value={draft}
              onChange={(e) => {
                setDraft(e.target.value);
                if (sendError) setSendError(null);
              }}
              onKeyDown={onKeyDown}
              rows={1}
              placeholder={t.placeholder}
              aria-describedby="chat-hint"
              aria-invalid={sendError ? true : undefined}
              className="max-h-40 min-h-10 flex-1 resize-none bg-transparent py-2 text-base leading-snug outline-none [field-sizing:content] placeholder:text-muted focus-visible:outline-none"
            />
            <button
              type="submit"
              disabled={length === 0}
              aria-label={t.send}
              className="grid size-10 shrink-0 place-items-center rounded-xl border-2 border-ink bg-volt text-ink transition-transform duration-150 hover:-translate-y-0.5 disabled:pointer-events-none disabled:opacity-50"
            >
              <SendHorizontal className="size-[18px]" aria-hidden />
            </button>
          </div>
          <div className="mt-1.5 flex items-start justify-between gap-3 px-1">
            <p id="chat-hint" className={cn("text-xs", sendError ? "font-medium text-danger" : "text-muted")} aria-live="polite">
              {sendError ?? <span className="hidden sm:inline">{t.hint}</span>}
            </p>
            {length > MAX_BODY - 200 && (
              <p className={cn("shrink-0 font-mono text-xs", length > MAX_BODY ? "text-danger" : "text-muted")}>
                {fmt(t.count, { n: length, max: MAX_BODY })}
              </p>
            )}
          </div>
        </form>
      )}
    </>
  );
}

function Bubble({ message, mine, grouped }: { message: ChatMessage; mine: boolean; grouped: boolean }) {
  const t = usePrefs().t.chat;
  return (
    <li className={cn("flex", mine ? "justify-end" : "justify-start", !grouped && "pt-1.5")}>
      <div className={cn("flex max-w-[85%] flex-col", mine ? "items-end" : "items-start")}>
        <p
          // A chat bubble, not a card.
          data-impeccable-ignore="nested-cards"
          className={cn(
            "whitespace-pre-wrap break-words rounded-2xl border-2 px-3.5 py-2 text-[15px] leading-relaxed",
            mine ? "rounded-br-md border-ink bg-volt text-ink" : "rounded-bl-md border-line bg-surface-2 text-fg",
            message.pending && "opacity-70",
          )}
        >
          {message.body}
        </p>
        <span className="mt-0.5 px-1 text-[11px] text-muted">
          {message.pending ? (
            t.sending
          ) : (
            <>
              {mine && <span className="sr-only">{t.you}, </span>}
              <time dateTime={message.created_at} className="font-mono">
                {formatKarachiTime(message.created_at)}
              </time>
            </>
          )}
        </span>
      </div>
    </li>
  );
}

function ChatSkeleton() {
  return (
    <div className="space-y-3" aria-hidden>
      {[60, 40, 72].map((w, i) => (
        <div key={i} className={cn("flex", i % 2 ? "justify-end" : "justify-start")}>
          <span className="h-10 rounded-2xl bg-surface-2 motion-safe:animate-pulse" style={{ width: `${w}%` }} />
        </div>
      ))}
    </div>
  );
}
