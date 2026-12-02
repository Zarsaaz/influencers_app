"use client";

import { Banknote, LayoutGrid, MailWarning, MapPin, RefreshCw, RotateCcw, SearchX, Send, UserRound, X, Zap } from "lucide-react";
import { AnimatePresence } from "motion/react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useMe } from "@/components/app/me-context";
import { EmptyState } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { Sticker } from "@/components/ui/sticker";
import { SwipeCard, swipeButtonClasses, type SwipeDir } from "@/components/ui/swipe";
import { BUY_SPARKS_HREF } from "@/features/billing/links";
import { Avatar } from "@/features/creator/avatar";
import { keyLabel, reasonText } from "@/features/creator/labels";
import { ToneIcon } from "@/features/creator/realness-card";
import { RatingInline } from "@/features/trust/rating";
import { fmt } from "@/i18n/format";
import { fmtNode } from "@/i18n/format-node";
import { hasCode } from "@/lib/api/problem";
import type { CreatorCard, Options, Product } from "@/lib/api/types";
import { formatPkrCompact } from "@/lib/money";
import { formatCompact, formatPercent } from "@/lib/numbers";
import { announceLeavingPage } from "@/lib/use-leave-safe-timeout";
import { offerHref, useCreatorDeck } from "./api";
import { BandChip, BoostedMark, creatorHref, lowestRate, ThumbStrip } from "./creator-card";
import type { FilterChange } from "./filter-bar";
import { DECK_PER_PAGE, DECK_POSITION_KEY, searchKey, toQuery, type Filters } from "./filters";
import { PassUpsell } from "./pass-upsell";

/** Fetch the next batch when this many cards (or fewer) are left. */
const LOW_WATER = 3;

function readPosition(key: string): number {
  try {
    const saved = JSON.parse(sessionStorage.getItem(DECK_POSITION_KEY) ?? "null") as { key?: string; pos?: number } | null;
    return saved?.key === key && Number.isInteger(saved.pos) && (saved.pos ?? 0) > 0 ? (saved.pos ?? 0) : 0;
  } catch {
    return 0;
  }
}

function writePosition(key: string, pos: number) {
  try {
    sessionStorage.setItem(DECK_POSITION_KEY, JSON.stringify({ key, pos }));
  } catch {
    // Private mode or blocked storage: the deck just starts from the top next time.
  }
}

/** Arrow keys drive the deck, except while typing in a field or using a shortcut. */
function isTypingTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  return target.isContentEditable || ["INPUT", "SELECT", "TEXTAREA"].includes(target.tagName);
}

/**
 * Swipe mode: one creator at a time in the landing deck's style. Drag or flick, use the buttons, or
 * the arrow keys: left skips, right opens the offer composer for that creator. The next batch loads
 * as the deck runs low, and the position survives a trip to a profile and back.
 */
export function BrandDeck({
  filters,
  onChange,
  onGrid,
  options,
  passProduct,
  autoFocus = false,
}: {
  filters: Filters;
  onChange: FilterChange;
  onGrid: () => void;
  options: Options | undefined;
  passProduct: Product | undefined;
  /** Focus the deck on mount (the brand just picked swipe mode). */
  autoFocus?: boolean;
}) {
  const me = useMe();
  const { t: all } = usePrefs();
  const t = all.swipe;
  const router = useRouter();
  const verified = Boolean(me.user.email_verified_at);
  const deckRef = useRef<HTMLDivElement>(null);
  const wrapRef = useRef<HTMLDivElement>(null);
  const [shouldFocus] = useState(autoFocus);
  useEffect(() => {
    if (!shouldFocus) return;
    deckRef.current?.focus({ preventScroll: true });
    // Bring the card and its buttons into view (scroll-margin keeps them above the phone tab bar).
    wrapRef.current?.scrollIntoView({ block: "end" });
  }, [shouldFocus]);

  const query = useMemo(() => {
    const q = toQuery(filters, DECK_PER_PAGE, 1);
    delete q.page; // the deck pages on its own
    return q;
  }, [filters]);
  const deck = useCreatorDeck(query);
  // Per account and search: another brand signing in on this tab starts from the top.
  const key = `${me.user.id}:${searchKey(filters)}`;

  const [pos, setPos] = useState(() => readPosition(key));
  const [exitDir, setExitDir] = useState<SwipeDir>(1);
  const [seenKey, setSeenKey] = useState(key);
  if (key !== seenKey) {
    setSeenKey(key);
    setPos(0);
  }

  const items = useMemo(() => {
    const seen = new Set<string>();
    const out: CreatorCard[] = [];
    for (const page of deck.data?.pages ?? []) {
      for (const c of page.items) {
        if (!seen.has(c.username)) {
          seen.add(c.username);
          out.push(c);
        }
      }
    }
    return out;
  }, [deck.data]);
  const total = deck.data?.pages[0]?.total ?? 0;
  const top = items[pos];

  const { hasNextPage, isFetchingNextPage, fetchNextPage } = deck;
  useEffect(() => {
    if (hasNextPage && !isFetchingNextPage && items.length - pos <= LOW_WATER) void fetchNextPage();
  }, [hasNextPage, isFetchingNextPage, fetchNextPage, items.length, pos]);

  const swipe = useCallback(
    (dir: SwipeDir) => {
      if (!top) return;
      setExitDir(dir);
      setPos(pos + 1);
      writePosition(key, pos + 1);
      if (dir === 1) {
        announceLeavingPage();
        router.push(offerHref(top.username));
      }
    },
    [top, pos, key, router],
  );

  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      if (e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey || isTypingTarget(e.target)) return;
      if (e.key === "ArrowLeft") {
        e.preventDefault();
        swipe(-1);
      } else if (e.key === "ArrowRight") {
        e.preventDefault();
        swipe(1);
      }
    }
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [swipe]);

  const restart = () => {
    setPos(0);
    writePosition(key, 0);
  };

  let stage: ReactNode;
  if (hasCode(deck.error, "pass_required")) {
    return (
      <div className="mt-6">
        <PassUpsell
          variant="required"
          product={passProduct}
          onRemoveFilters={() => onChange({ min_er: "", min_realness: "" }, "push")}
        />
      </div>
    );
  } else if (deck.isError && !deck.data) {
    return (
      <Alert
        className="mt-6"
        tone="error"
        title={all.discover.error}
        action={
          <button type="button" onClick={() => deck.refetch()} className={buttonClasses("outline", "sm")}>
            <RefreshCw className="size-4" aria-hidden /> {all.common.retry}
          </button>
        }
      />
    );
  } else if (deck.isPending || (!top && isFetchingNextPage)) {
    stage = <div className="absolute inset-0 rounded-[30px] border-2 border-line bg-surface-2 motion-safe:animate-pulse" aria-hidden />;
  } else if (items.length === 0) {
    return (
      <div className="mt-6">
        <EmptyState icon={<SearchX />} title={t.emptyTitle} body={t.emptyBody} />
      </div>
    );
  } else if (!top) {
    stage = (
      <div className="box absolute inset-0 flex flex-col items-center justify-center rounded-[30px] p-8 text-center">
        <span className="grid size-14 place-items-center rounded-full bg-surface-2 text-accent-text" aria-hidden>
          <RotateCcw className="size-7" />
        </span>
        <h2 className="mt-5 font-display text-2xl font-extrabold tracking-[-0.03em]">{t.endTitle}</h2>
        <p className="mt-2 max-w-xs text-sm leading-relaxed text-muted">{t.endBody}</p>
        <div className="mt-6 flex flex-wrap justify-center gap-3">
          <button type="button" onClick={restart} className={buttonClasses("volt", "sm")}>
            <RotateCcw className="size-4" aria-hidden /> {t.restart}
          </button>
          <button type="button" onClick={onGrid} className={buttonClasses("outline", "sm")}>
            <LayoutGrid className="size-4" aria-hidden /> {t.toGrid}
          </button>
        </div>
      </div>
    );
  } else {
    stage = (
      <AnimatePresence initial={false} custom={exitDir}>
        {items
          .slice(pos, pos + 3)
          .map((c, i) => <DeckCard key={c.username} creator={c} depth={i} onSwipe={swipe} options={options} />)
          .reverse()}
      </AnimatePresence>
    );
  }

  return (
    <div ref={wrapRef} className="mx-auto mt-8 w-full max-w-[400px] scroll-mb-24 lg:scroll-mb-8">
      <div className="mb-4 flex items-center justify-between gap-3 px-1">
        <p className="text-sm font-medium text-muted">
          {top && total > 0 ? (
            fmtNode(t.position, {
              n: <span className="font-mono">{pos + 1}</span>,
              total: <span className="font-mono">{total}</span>,
            })
          ) : (
            t.label
          )}
        </p>
        <Link
          href={BUY_SPARKS_HREF}
          aria-label={fmt(all.shell.sparksLabel, { n: me.wallet.sparks })}
          className="tap-target relative inline-flex items-center gap-1.5 rounded-full border-2 border-ink bg-volt px-3 py-1 font-mono text-xs font-bold text-ink shadow-[2px_2px_0_0_var(--pop-shadow)] transition-transform hover:-translate-y-0.5"
        >
          <Zap className="size-3.5 fill-ink" aria-hidden />
          {me.wallet.sparks.toLocaleString("en-PK")} <span className="font-sans">{t.sparks}</span>
        </Link>
      </div>

      <div
        ref={deckRef}
        role="group"
        tabIndex={-1}
        aria-roledescription={all.nav.cardStack}
        aria-label={t.deckLabel}
        aria-describedby="deck-keys"
        className="relative h-[470px] rounded-[30px] outline-offset-8 sm:h-[520px]"
      >
        {stage}
      </div>

      {top && (
        <div className="mt-7 flex items-start justify-center gap-6">
          <DeckAction label={t.skip}>
            <button
              type="button"
              onClick={() => swipe(-1)}
              aria-label={t.skip}
              aria-keyshortcuts="ArrowLeft"
              className={swipeButtonClasses("skip")}
            >
              <X className="size-6" strokeWidth={3} />
            </button>
          </DeckAction>
          <DeckAction label={t.profile}>
            <Link
              href={creatorHref(top.username)}
              aria-label={fmt(t.profileOf, { name: top.display_name })}
              className={swipeButtonClasses("neutral", "mt-1")}
            >
              <UserRound className="size-5" strokeWidth={2.5} />
            </Link>
          </DeckAction>
          <DeckAction label={t.send}>
            <button
              type="button"
              onClick={() => swipe(1)}
              aria-label={fmt(all.card.sendOfferTo, { name: top.display_name })}
              aria-keyshortcuts="ArrowRight"
              className={swipeButtonClasses("send")}
            >
              <Send className="size-7" strokeWidth={2.5} />
            </button>
          </DeckAction>
        </div>
      )}

      <p id="deck-keys" className="mt-5 hidden text-center text-sm text-muted md:block">
        {t.keys}
      </p>
      {!verified && (
        <p className="mt-3 flex items-center justify-center gap-2 text-center text-sm font-medium text-muted">
          <MailWarning className="size-4 shrink-0" aria-hidden /> {t.verifyNote}
        </p>
      )}
    </div>
  );
}

function DeckAction({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex w-20 flex-col items-center gap-2">
      <div className="grid h-16 place-items-center">{children}</div>
      <span aria-hidden className="text-xs font-semibold text-muted">
        {label}
      </span>
    </div>
  );
}

function DeckCard({
  creator,
  depth,
  onSwipe,
  options,
}: {
  creator: CreatorCard;
  depth: number;
  onSwipe: (dir: SwipeDir) => void;
  options: Options | undefined;
}) {
  const { t: all, lang } = usePrefs();
  const t = all.card;
  const s = all.swipe;
  const niche = keyLabel(creator.niche, options?.niches, lang);
  const city = keyLabel(creator.city, options?.cities, lang);
  const rate = lowestRate(creator.rates);
  const reason = creator.top_reasons[0];

  return (
    <SwipeCard
      depth={depth}
      onSwipe={onSwipe}
      yes={s.yes}
      no={s.no}
      className="select-none [&_img]:pointer-events-none"
    >
      <div className="relative h-[38%]">
        <ThumbStrip creator={creator} className="h-full" />
        <div className="absolute left-4 top-4">
          {niche && (
            <Sticker color="cream" rotate={-4}>
              {niche}
            </Sticker>
          )}
        </div>
        {creator.paid_only && (
          <div className="absolute right-4 top-4">
            <Sticker color="volt" icon={<Banknote />} rotate={5}>
              {t.paidOnly}
            </Sticker>
          </div>
        )}
        {creator.boosted && <BoostedMark className="absolute bottom-3 right-4" />}
      </div>

      <div className="flex h-[62%] flex-col gap-3 px-5 pb-5">
        <Avatar
          src={creator.profile_picture_url}
          name={creator.display_name || creator.username}
          className="-mt-8 size-16 text-2xl"
        />
        <div className="min-w-0">
          <h2 className="truncate font-display text-2xl font-extrabold leading-tight tracking-tight">
            {creator.display_name}
          </h2>
          <p className="mt-0.5 flex min-w-0 items-center gap-1.5 text-sm text-muted">
            <span className="truncate">@{creator.username}</span>
            {city && (
              <>
                <MapPin className="size-3.5 shrink-0" aria-hidden />
                <span className="truncate">{city}</span>
              </>
            )}
            <RatingInline rating={creator.rating} className="ml-1 shrink-0 text-fg" />
          </p>
        </div>

        <dl className="grid grid-cols-3 gap-2">
          <DeckStat label={t.followers}>{formatCompact(creator.followers_count)}</DeckStat>
          <DeckStat label={t.engagement}>
            {creator.engagement_rate === null ? "-" : formatPercent(creator.engagement_rate, 1)}
          </DeckStat>
          <DeckStat label={t.fromLabel}>{rate === null ? "-" : formatPkrCompact(rate)}</DeckStat>
        </dl>

        {reason && (
          <p className="flex gap-2 text-sm leading-snug">
            <ToneIcon tone={reason.tone} />
            <span className="line-clamp-2">{reasonText(reason, all.realness)}</span>
          </p>
        )}

        <div className="mt-auto">
          <div className="mb-1.5 flex items-center justify-between gap-2">
            <span className="text-xs font-semibold text-muted">{t.realness}</span>
            <span className="flex items-center gap-2">
              <BandChip band={creator.band} />
              <span className="font-mono text-sm font-bold">
                {creator.realness === null ? t.noScore : `${creator.realness}/100`}
              </span>
            </span>
          </div>
          <div className="h-3 overflow-hidden rounded-full border-2 border-ink bg-surface-2">
            <div className="h-full rounded-full bg-volt" style={{ width: `${Math.max(0, Math.min(100, creator.realness ?? 0))}%` }} />
          </div>
        </div>
      </div>
    </SwipeCard>
  );
}

function DeckStat({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex min-w-0 flex-col-reverse rounded-2xl bg-surface-2 px-3 py-2.5">
      <dt className="truncate text-[11px] font-medium text-muted">{label}</dt>
      <dd className="truncate font-mono text-lg font-semibold tracking-tight">{children}</dd>
    </div>
  );
}
