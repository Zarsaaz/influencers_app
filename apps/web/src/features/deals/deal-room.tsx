"use client";

import { ArrowLeft, AtSign, BadgeCheck, CalendarClock, CalendarDays, Clock, MapPin, SearchX, Send, Wallet } from "lucide-react";
import Link from "next/link";
import type { ReactNode } from "react";
import { EmptyState, Panel } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { BandChip, bandFor, creatorHref } from "@/features/brand/creator-card";
import { useOptions } from "@/features/creator/api";
import { Avatar } from "@/features/creator/avatar";
import { instagramUrl } from "@/features/creator/instagram-card";
import { keyLabel } from "@/features/creator/labels";
import { fmt } from "@/i18n/format";
import { fmtNode } from "@/i18n/format-node";
import { problemMessage } from "@/lib/api/problem";
import type { Deal, DealSide, Options } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatPkr } from "@/lib/money";
import { formatCompact, formatDay, formatKarachiDate, formatKarachiTime } from "@/lib/numbers";
import { availableActions } from "./actions";
import { useDeal } from "./api";
import { DealChat } from "./chat";
import { Countdown } from "./countdown";
import { ActionButton, useActionRunner } from "./deal-actions";
import { groupOf } from "./groups";
import { DealStatusChip, statusIcon } from "./labels";

function listHref(side: DealSide, deal?: Pick<Deal, "status">): string {
  const base = side === "brand" ? "/brand/deals" : "/creator/offers";
  return deal ? `${base}?tab=${groupOf(deal.status)}` : base;
}

/** An offer past its 72 hours that the expiry job hasn't closed yet (the API then allows nothing). */
function isLapsed(deal: Pick<Deal, "status" | "allowed_actions">): boolean {
  return deal.status === "offered" && deal.allowed_actions.length === 0;
}

function otherName(deal: Deal): string {
  return deal.viewer_role === "brand" ? deal.creator.display_name : deal.brand.brand_name;
}

function BackLink({ side, deal }: { side: DealSide; deal?: Deal }) {
  const t = usePrefs().t.room;
  return (
    <Link
      href={listHref(side, deal)}
      className="mb-5 inline-flex h-10 items-center gap-2 rounded-full pr-3 text-sm font-semibold text-muted transition-colors hover:text-fg"
    >
      <ArrowLeft className="size-4" aria-hidden /> {side === "brand" ? t.backBrand : t.backCreator}
    </Link>
  );
}

/**
 * The deal room (SPEC §4, §12), shared by /brand/deals/[id] and /creator/deals/[id]: status and the
 * other party, the next moves (`allowed_actions` only), the offer's details, its timeline and the
 * chat. Seeded with the server-rendered deal; open deals refresh every 15s while visible.
 */
export function DealRoom({ initialDeal, initialOptions }: { initialDeal: Deal; initialOptions: Options | null }) {
  const query = useDeal(initialDeal.id, initialDeal);
  const deal = query.data ?? initialDeal;
  const options = useOptions(initialOptions);
  const chatOpen = deal.chat.open;

  return (
    <>
      <BackLink side={deal.viewer_role} deal={deal} />

      {/* Phones: header, then the chat once it is open (else the details first), then the timeline.
          Wide screens: everything about the deal on the left, the chat pinned on the right. */}
      <div className="flex flex-col gap-6 xl:grid xl:grid-cols-[minmax(0,1fr)_25rem] xl:items-start">
        <div className="contents xl:flex xl:flex-col xl:gap-6">
          <Header deal={deal} className="order-first xl:order-none" />
          <Details deal={deal} options={options.data} className={cn(chatOpen ? "order-2" : "order-1", "xl:order-none")} />
          <Timeline deal={deal} className="order-3 xl:order-none" />
        </div>
        <DealChat
          deal={deal}
          className={cn(
            chatOpen ? "order-1 xl:h-[calc(100dvh-8rem)] xl:max-h-[48rem]" : "order-2",
            "xl:sticky xl:top-24 xl:order-none",
          )}
        />
      </div>
    </>
  );
}

function Header({ deal, className }: { deal: Deal; className?: string }) {
  const { t: all } = usePrefs();
  const t = all.room;
  const name = otherName(deal);
  // Past `expires_at` the API allows nothing more; the expiry job closes it within a minute.
  const statusLine = isLapsed(deal) ? t.lapsed[deal.viewer_role] : t.status[deal.viewer_role][deal.status];
  const reason = deal.status === "declined" ? deal.decline_reason : deal.status === "cancelled" ? deal.cancel_reason : deal.status === "disputed" ? deal.dispute_reason : null;
  const revision = deal.status === "accepted" && Boolean(deal.revision_note);

  return (
    <header className={cn("box @container rounded-[32px] p-5 md:p-7", className)}>
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
        <DealStatusChip status={deal.status} revision={revision} />
        {deal.status === "offered" && <Countdown expiresAt={deal.expires_at} />}
      </div>
      <h1 className="mt-3 font-display text-3xl font-extrabold leading-[1.05] tracking-[-0.04em] [overflow-wrap:anywhere] md:text-4xl">
        {deal.title}
      </h1>
      {statusLine && <p className="mt-2 max-w-[65ch] leading-relaxed text-muted">{fmt(statusLine, { name })}</p>}
      {reason && <p className="mt-1 max-w-[65ch] text-sm leading-relaxed">{fmt(t.reason, { reason })}</p>}
      {revision && deal.revision_note && (
        <p className="mt-1 max-w-[65ch] text-sm leading-relaxed">{fmt(t.revisionNote, { note: deal.revision_note })}</p>
      )}

      <div className="mt-6 flex flex-col gap-5 border-t-[length:var(--box-border)] border-line pt-5 @3xl:flex-row @3xl:items-center @3xl:justify-between">
        {deal.viewer_role === "creator" ? <BrandParty deal={deal} /> : <CreatorParty deal={deal} />}
        <ActionBar deal={deal} />
      </div>
    </header>
  );
}

/** The brand, as the creator sees it: name, verified badge and pays-on-time record. */
function BrandParty({ deal }: { deal: Deal }) {
  const { t: all, lang } = usePrefs();
  const t = all.room;
  const b = deal.brand;
  const pot = b.pays_on_time;
  const options = useOptions(null);
  const city = keyLabel(b.city, options.data?.cities, lang);

  return (
    <div className="flex min-w-0 items-start gap-3">
      <Avatar src={null} name={b.brand_name} className="size-14 bg-chai text-2xl" />
      <div className="min-w-0">
        <p className="text-sm text-muted">{t.from}</p>
        <p className="flex min-w-0 items-center gap-1.5 font-display text-xl font-bold leading-tight tracking-tight">
          <span className="truncate">{b.brand_name}</span>
          {b.verified && (
            <span className="inline-flex shrink-0 text-accent-text" title={all.deal.verified}>
              <BadgeCheck className="size-5" aria-hidden />
              <span className="sr-only">{all.deal.verified}</span>
            </span>
          )}
        </p>
        <p className="mt-1 text-sm">
          <span className="font-semibold">{t.paysOnTime}: </span>
          {pot.label === "new" || pot.score === null ? (
            <span className="text-muted">{t.paysNew}</span>
          ) : (
            <>
              {fmtNode(t.paysScore, { score: <span className="font-mono font-semibold">{pot.score}</span> })}
              <span className="text-muted"> · {fmtNode(t.paysBasis, { n: <span className="font-mono">{pot.paid_count}</span> })}</span>
            </>
          )}
        </p>
        {(city || b.instagram_handle) && (
          <p className="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-sm text-muted">
            {city && (
              <span className="inline-flex items-center gap-1">
                <MapPin className="size-3.5" aria-hidden /> {city}
              </span>
            )}
            {b.instagram_handle && (
              <a
                href={instagramUrl(b.instagram_handle)}
                target="_blank"
                rel="noopener noreferrer"
                className="inline-flex items-center gap-1 underline-offset-4 hover:text-fg hover:underline"
              >
                <AtSign className="size-3.5" aria-hidden />
                {b.instagram_handle}
              </a>
            )}
          </p>
        )}
      </div>
    </div>
  );
}

/** The creator, as the brand sees it: avatar, @username, followers and Real-ness. */
function CreatorParty({ deal }: { deal: Deal }) {
  const { t: all } = usePrefs();
  const t = all.room;
  const c = deal.creator;
  const band = bandFor(c.realness);

  return (
    <div className="flex min-w-0 items-start gap-3">
      <Avatar src={c.profile_picture_url} name={c.display_name} className="size-14 text-2xl" />
      <div className="min-w-0">
        <p className="text-sm text-muted">{t.to}</p>
        <p className="truncate font-display text-xl font-bold leading-tight tracking-tight">{c.display_name}</p>
        <p className="mt-0.5 flex flex-wrap items-center gap-x-2 gap-y-1 text-sm text-muted">
          {c.username && (
            <Link href={creatorHref(c.username)} className="font-semibold underline-offset-4 hover:text-fg hover:underline">
              @{c.username}
            </Link>
          )}
          {c.followers_count !== null && (
            <span>
              <span className="font-mono">{formatCompact(c.followers_count)}</span> {t.followers}
            </span>
          )}
        </p>
        {c.realness !== null && (
          <p className="mt-1.5 flex items-center gap-1.5 text-sm font-semibold">
            {t.realness} <span className="font-mono">{c.realness}</span> <BandChip band={band} />
          </p>
        )}
      </div>
    </div>
  );
}

/** The viewer's next moves: buttons for `allowed_actions`, confirm dialogs, and what happened. */
function ActionBar({ deal }: { deal: Deal }) {
  const { t: all } = usePrefs();
  const actions = availableActions(deal);
  const runner = useActionRunner(deal.id, otherName(deal));
  if (!actions.length && !runner.invalidState && !runner.succeeded) return null;
  const busy = runner.pendingAction !== null;

  return (
    <div className="flex flex-col gap-3 @3xl:items-end">
      {actions.length > 0 && (
        <div role="group" aria-label={all.room.actionsTitle} className="flex flex-wrap gap-3 @3xl:justify-end">
          {actions.map((action) => (
            <ActionButton
              key={action}
              action={action}
              pending={runner.pendingAction === action}
              disabled={busy}
              onClick={() => runner.start(action)}
            />
          ))}
        </div>
      )}
      <div aria-live="polite" className="empty:hidden">
        {runner.invalidState && (
          <Alert tone="info" className="@3xl:max-w-sm">
            {all.deal.invalidState}
          </Alert>
        )}
        {runner.inlineError !== null && (
          <Alert tone="error" className="@3xl:max-w-sm">
            {problemMessage(runner.inlineError, all)}
          </Alert>
        )}
        {/* The chip, status line and timeline already show the result; announce it for screen readers. */}
        {runner.succeeded && all.deal.done[runner.succeeded] && <p className="sr-only">{all.deal.done[runner.succeeded]}</p>}
      </div>
      {runner.dialogNode}
    </div>
  );
}

function Fact({ icon, label, children }: { icon: ReactNode; label: string; children: ReactNode }) {
  return (
    <div className="flex min-w-0 items-start gap-3 rounded-2xl bg-surface-2 px-4 py-3">
      <span className="mt-0.5 text-muted [&>svg]:size-[18px]" aria-hidden>
        {icon}
      </span>
      <div className="min-w-0">
        <dt className="text-xs font-medium text-muted">{label}</dt>
        <dd className="mt-0.5 font-semibold">{children}</dd>
      </div>
    </div>
  );
}

function Details({ deal, options, className }: { deal: Deal; options: Options | undefined; className?: string }) {
  const { t: all, lang } = usePrefs();
  const t = all.room;
  const compensation = all.deal.compensation[deal.compensation] ?? deal.compensation;

  return (
    <Panel title={t.detailsTitle} className={cn("@container", className)}>
      <dl className="grid gap-3 @md:grid-cols-2">
        <Fact icon={<Wallet />} label={t.pay}>
          {deal.amount_paisa !== null ? (
            <>
              <span className="font-mono">{formatPkr(deal.amount_paisa)}</span>
              {deal.compensation === "paid_plus_product" && <span className="font-normal text-muted"> {all.deal.plusProduct}</span>}
            </>
          ) : (
            compensation
          )}
          {deal.amount_paisa !== null && <span className="block text-xs font-normal text-muted">{compensation}</span>}
        </Fact>
        <Fact icon={<CalendarDays />} label={t.deadline}>
          <span className="font-mono">{formatDay(deal.deadline, true)}</span>
        </Fact>
        <Fact icon={<CalendarClock />} label={t.paymentDue}>
          <span className="font-mono">{formatDay(deal.payment_due, true)}</span>
        </Fact>
        {deal.status === "offered" ? (
          <Fact icon={<Clock />} label={t.replyBy}>
            <span className="font-mono">
              {formatKarachiDate(deal.expires_at)}, {formatKarachiTime(deal.expires_at)}
            </span>
          </Fact>
        ) : (
          <Fact icon={<Send />} label={t.sent}>
            <span className="font-mono">{formatKarachiDate(deal.created_at)}</span>
          </Fact>
        )}
      </dl>

      <section className="mt-6">
        <h3 className="text-sm font-semibold text-muted">{t.deliverables}</h3>
        <ul className="mt-2 divide-y divide-line rounded-2xl border-2 border-line">
          {deal.deliverables.map((d, i) => (
            <li key={`${d.kind}-${i}`} className="flex flex-col gap-0.5 px-4 py-3 sm:flex-row sm:items-baseline sm:gap-3">
              <span className="shrink-0 font-semibold">
                <span className="font-mono">{d.count}</span> × {keyLabel(d.kind, options?.deliverable_kinds, lang) ?? d.kind}
              </span>
              {d.notes && <span className="text-sm text-muted">{d.notes}</span>}
            </li>
          ))}
        </ul>
      </section>

      {deal.product_details && (
        <section className="mt-6">
          <h3 className="text-sm font-semibold text-muted">{t.product}</h3>
          <p className="mt-2 max-w-[65ch] whitespace-pre-line leading-relaxed">{deal.product_details}</p>
        </section>
      )}

      <section className="mt-6">
        <h3 className="text-sm font-semibold text-muted">{t.brief}</h3>
        <p className="mt-2 max-w-[65ch] whitespace-pre-line leading-relaxed [overflow-wrap:anywhere]">{deal.brief}</p>
      </section>
    </Panel>
  );
}

function Timeline({ deal, className }: { deal: Deal; className?: string }) {
  const t = usePrefs().t.room;
  const events = deal.timeline;
  if (!events.length) return null;
  return (
    <Panel title={t.timelineTitle} className={className}>
      <ol className="space-y-0">
        {events.map((e, i) => {
          const Icon = statusIcon(e.status);
          const last = i === events.length - 1;
          return (
            <li key={`${e.status}-${e.at}`} className="relative flex gap-3 pb-5 last:pb-0">
              {!last && <span aria-hidden className="absolute left-[17px] top-9 h-[calc(100%-2.25rem)] w-0.5 bg-line" />}
              <span
                aria-hidden
                className={cn(
                  "grid size-9 shrink-0 place-items-center rounded-full border-2",
                  last ? "border-ink bg-volt text-ink" : "border-line bg-surface-2 text-muted",
                )}
              >
                <Icon className="size-4" />
              </span>
              <div className="min-w-0 pt-1.5">
                <p className="font-semibold leading-tight">{t.timeline[e.status] ?? e.status}</p>
                <p className="mt-0.5 text-sm text-muted">
                  <time dateTime={e.at} className="font-mono">
                    {formatKarachiDate(e.at)}, {formatKarachiTime(e.at)}
                  </time>
                </p>
              </div>
            </li>
          );
        })}
      </ol>
    </Panel>
  );
}

/** A deal that doesn't exist or isn't the viewer's (the API answers 404 to non-participants). */
export function DealNotFound({ side }: { side: DealSide }) {
  const t = usePrefs().t.room;
  return (
    <>
      <BackLink side={side} />
      <Panel>
        <EmptyState
          icon={<SearchX />}
          title={t.notFoundTitle}
          body={t.notFoundBody}
          action={
            <Link href={listHref(side)} className={buttonClasses("volt", "sm")}>
              {side === "brand" ? t.backBrand : t.backCreator}
            </Link>
          }
        />
      </Panel>
    </>
  );
}
