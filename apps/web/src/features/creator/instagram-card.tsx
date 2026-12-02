"use client";

import { BadgeCheck, ExternalLink } from "lucide-react";
import { useMe } from "@/components/app/me-context";
import { Panel } from "@/components/app/page-parts";
import { useCopy } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { Sticker } from "@/components/ui/sticker";
import { fmt } from "@/i18n/format";
import type { Me } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatCompact, formatRelative } from "@/lib/numbers";
import { useNow } from "@/lib/use-now";
import { Avatar } from "./avatar";
import { RefreshButton } from "./refresh-button";

type Instagram = NonNullable<Me["instagram"]>;

export function instagramUrl(username: string) {
  return `https://www.instagram.com/${encodeURIComponent(username)}/`;
}

/** Avatar, name, @username and the headline counts of the connected account. */
export function InstagramSummary({ ig, className }: { ig: Instagram; className?: string }) {
  const t = useCopy().ig;
  return (
    <div className={cn("flex min-w-0 items-center gap-4", className)}>
      <Avatar src={ig.profile_picture_url} name={ig.name || ig.username} className="size-14 text-xl" />
      <div className="min-w-0">
        <p className="truncate font-display text-lg font-bold tracking-tight">{ig.name || `@${ig.username}`}</p>
        {ig.name && <p className="truncate text-sm text-muted">@{ig.username}</p>}
        <p className="mt-1 flex flex-wrap gap-x-3 text-sm text-muted">
          <span>
            <span className="font-mono font-semibold text-fg">{formatCompact(ig.followers_count)}</span> {t.followers}
          </span>
          <span>
            <span className="font-mono font-semibold text-fg">{formatCompact(ig.media_count)}</span> {t.posts}
          </span>
        </p>
      </div>
    </div>
  );
}

/**
 * "3 min ago", only once mounted (null before): the server render and hydration never contain a
 * relative time, so the minute ticking over in between can't cause a mismatch.
 */
function useRelative(iso: string | null | undefined): string | null {
  const t = useCopy();
  const now = useNow();
  if (!iso || now === null) return null;
  return formatRelative(iso, t.relative, now);
}

/** "Synced 2 h ago" (after mount; null until then), or "Not synced yet". */
export function useLastSynced(ig: Instagram | null): string | null {
  const t = useCopy();
  const when = useRelative(ig?.last_synced_at);
  if (!ig?.last_synced_at) return t.ig.neverSynced;
  return when ? fmt(t.ig.lastSynced, { when }) : null;
}

/** The connected account shown at the top of onboarding: who's signing up. */
export function ConnectedAccount() {
  const me = useMe();
  const t = useCopy();
  if (!me.instagram) return null;
  return (
    // Sized by its own width: a row on a full-width page, stacked in onboarding's side column.
    <div className="box @container rounded-3xl p-5 md:p-6">
      <div className="flex flex-col gap-4 @md:flex-row @md:items-center @md:justify-between">
        <InstagramSummary ig={me.instagram} />
        <Sticker color="volt" icon={<BadgeCheck />} rotate={-3} className="self-start @md:self-center">
          {t.onboarding.connectedAs}
        </Sticker>
      </div>
    </div>
  );
}

/** /creator/profile: account details, last sync, any sync error and a refresh. */
export function InstagramCard() {
  const me = useMe();
  const all = useCopy();
  const t = all.ig;
  const ig = me.instagram;
  const syncedWhen = useRelative(ig?.last_synced_at);
  if (!ig) return null;

  return (
    <Panel title={all.profilePage.igTitle}>
      <InstagramSummary ig={ig} />
      <dl className="mt-5 divide-y-[length:var(--box-border)] divide-line border-y-[length:var(--box-border)] border-line text-sm">
        <div className="flex items-center justify-between gap-3 py-2.5">
          <dt className="text-muted">{t.accountLabel}</dt>
          <dd className="font-semibold">{t.accountTypes[ig.account_type] ?? ig.account_type}</dd>
        </div>
        <div className="flex items-center justify-between gap-3 py-2.5">
          <dt className="text-muted">{t.syncLabel}</dt>
          <dd className="min-h-5 font-semibold">{ig.last_synced_at ? syncedWhen : t.neverSynced}</dd>
        </div>
      </dl>

      {ig.sync_error && (
        <Alert tone="error" title={t.syncErrorTitle} className="mt-4">
          {t.syncErrorBody}
        </Alert>
      )}

      <div className="mt-5 flex flex-col gap-3">
        <RefreshButton />
        <a
          href={instagramUrl(ig.username)}
          target="_blank"
          rel="noopener noreferrer"
          className="inline-flex items-center gap-1.5 text-sm font-semibold underline decoration-2 underline-offset-4 hover:text-accent-text"
        >
          {fmt(t.openProfile, { username: ig.username })} <ExternalLink className="size-3.5" aria-hidden />
        </a>
      </div>
    </Panel>
  );
}
