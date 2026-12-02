"use client";

import { BadgeCheck, CircleDashed, ExternalLink, Heart, MessageCircle } from "lucide-react";
import type { ReactNode } from "react";
import { Panel } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { Thumb } from "@/features/brand/creator-card";
import { fmt } from "@/i18n/format";
import { fmtNode } from "@/i18n/format-node";
import type { Deal } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatCount, formatKarachiDate, formatKarachiTime } from "@/lib/numbers";
import { safeExternalHref } from "@/lib/safe-url";

/** "www.instagram.com/reel/C0deAbc123x" for display (the link itself keeps the full URL). */
function shortUrl(url: string): string {
  return url.replace(/^https?:\/\//, "").replace(/\/$/, "");
}

function Metric({ icon, label, value }: { icon: ReactNode; label: string; value: number }) {
  return (
    <div className="flex min-w-0 flex-col-reverse gap-0.5 rounded-2xl bg-surface-2 px-3.5 py-2.5">
      <dt className="flex items-center gap-1.5 text-xs font-medium text-muted [&>svg]:size-3.5">
        {icon} {label}
      </dt>
      <dd className="font-mono text-xl font-semibold tracking-tight">{formatCount(value)}</dd>
    </div>
  );
}

/**
 * The submitted deliverable (SPEC §8): the Instagram permalink, whether verification found it on the
 * creator's connected account, the likes and comments it recorded, and when it was submitted.
 * While a revision is requested it is the last submission, so the creator can see what to change.
 */
export function PostCard({ deal, className }: { deal: Deal; className?: string }) {
  const { t: all } = usePrefs();
  const t = all.room;
  if (!deal.post_url) return null;
  const m = deal.post_metrics;
  const previous = deal.status === "accepted" && Boolean(deal.revision_note);
  const postHref = safeExternalHref(deal.post_url) ?? undefined;
  const type = m ? (t.mediaTypes[m.media_type] ?? null) : null;

  return (
    <Panel title={previous ? t.lastPostTitle : t.postTitle} className={cn("@container", className)}>
      <div className="flex gap-4 @lg:gap-5">
        <a
          href={postHref}
          target="_blank"
          rel="noopener noreferrer"
          tabIndex={-1}
          aria-hidden
          className="block w-24 shrink-0 self-start overflow-hidden rounded-2xl border-2 border-ink @md:w-32"
        >
          <Thumb src={m?.thumbnail_url} index={2} className="aspect-[4/5] w-full" />
        </a>

        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            {deal.post_verified ? (
              <span className="inline-flex h-7 items-center gap-1.5 rounded-full border-2 border-ink bg-volt px-2.5 text-xs font-semibold text-ink">
                <BadgeCheck className="size-3.5" aria-hidden /> {t.postVerified}
              </span>
            ) : (
              <span className="inline-flex h-7 items-center gap-1.5 rounded-full border-2 border-line px-2.5 text-xs font-semibold text-muted">
                <CircleDashed className="size-3.5" aria-hidden /> {t.postUnverified}
              </span>
            )}
            {type && <span className="text-sm font-medium text-muted">{type}</span>}
          </div>

          <a
            href={postHref}
            target="_blank"
            rel="noopener noreferrer"
            className="mt-2 inline-flex max-w-full items-center gap-1.5 font-semibold underline decoration-2 underline-offset-4 hover:text-accent-text"
          >
            <span className="truncate">{shortUrl(deal.post_url)}</span>
            <ExternalLink className="size-3.5 shrink-0" aria-hidden />
            <span className="sr-only">({t.postOpen})</span>
          </a>

          {deal.submitted_at && (
            <p className="mt-1 text-sm text-muted">
              {fmtNode(t.postSubmitted, {
                date: (
                  <time dateTime={deal.submitted_at} className="font-mono">
                    {formatKarachiDate(deal.submitted_at)}, {formatKarachiTime(deal.submitted_at)}
                  </time>
                ),
              })}
            </p>
          )}

          {m && (
            <>
              <dl className="mt-4 grid max-w-sm grid-cols-2 gap-2">
                <Metric icon={<Heart />} label={t.likes} value={m.likes} />
                <Metric icon={<MessageCircle />} label={t.comments} value={m.comments} />
              </dl>
              <p className="mt-2 text-xs text-muted">{fmt(t.postNumbersAt, { date: formatKarachiDate(m.fetched_at) })}</p>
            </>
          )}
        </div>
      </div>
    </Panel>
  );
}
