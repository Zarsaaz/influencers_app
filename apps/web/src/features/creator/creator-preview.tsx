"use client";

import { Banknote, MapPin } from "lucide-react";
import { useMe } from "@/components/app/me-context";
import { usePrefs } from "@/components/providers";
import { Sticker } from "@/components/ui/sticker";
import type { Options } from "@/lib/api/types";
import { formatPkr, parseRupees, rupeesToPaisa } from "@/lib/money";
import { formatCompact } from "@/lib/numbers";
import { Avatar } from "./avatar";
import { keyLabel } from "./labels";

/** What the profile form holds right now (rates are the raw rupee strings being typed). */
export type CreatorDraft = {
  displayName: string;
  niche: string;
  city: string;
  rates: { rate_reel_paisa: string; rate_story_paisa: string; rate_post_paisa: string };
  paidOnly: boolean;
};

/**
 * The creator's card as brands will meet it, live from the profile form: name and handle, niche,
 * paid only, city, the three rates and the follower count from Instagram. Unset parts show their
 * label in a dashed or muted style, so the gaps are easy to spot.
 */
export function CreatorPreview({
  draft,
  options,
  className,
}: {
  draft: CreatorDraft;
  options: Options | undefined;
  className?: string;
}) {
  const me = useMe();
  const { t: all, lang } = usePrefs();
  const t = all.profileForm;
  const ig = me.instagram;
  const name = draft.displayName.trim() || (ig?.username ? `@${ig.username}` : t.displayName);
  const niche = draft.niche ? keyLabel(draft.niche, options?.niches, lang) : null;
  const city = draft.city ? keyLabel(draft.city, options?.cities, lang) : null;
  const rates = [
    { label: t.rateReel, raw: draft.rates.rate_reel_paisa },
    { label: t.rateStory, raw: draft.rates.rate_story_paisa },
    { label: t.ratePost, raw: draft.rates.rate_post_paisa },
  ].map(({ label, raw }) => {
    const parsed = parseRupees(raw);
    return { label, paisa: parsed.ok && parsed.rupees !== null ? rupeesToPaisa(parsed.rupees) : null };
  });

  return (
    <section aria-labelledby="creator-preview-title" className={className}>
      <h2 id="creator-preview-title" className="font-display text-lg font-bold tracking-tight">
        {t.previewTitle}
      </h2>
      <p className="mt-1 text-sm text-muted">{t.previewSub}</p>

      <div className="box mt-4 rounded-3xl p-5">
        <div className="flex min-w-0 items-center gap-3">
          <Avatar src={ig?.profile_picture_url ?? null} name={name} className="size-14 text-2xl" />
          <div className="min-w-0">
            <p className="truncate font-display text-lg font-bold leading-tight tracking-tight">{name}</p>
            {ig && <p className="truncate text-sm text-muted">@{ig.username}</p>}
          </div>
        </div>

        <div className="mt-3 flex flex-wrap items-center gap-x-2.5 gap-y-2">
          {niche ? (
            <Sticker color="cream" rotate={-2}>
              {niche}
            </Sticker>
          ) : (
            <span className="inline-flex h-7 items-center rounded-full border-2 border-dashed border-line px-3 text-sm text-muted">
              {t.niche}
            </span>
          )}
          {draft.paidOnly && (
            <Sticker color="volt" icon={<Banknote />} rotate={2}>
              {all.card.paidOnly}
            </Sticker>
          )}
          <span className="inline-flex items-center gap-1 text-sm font-medium text-muted">
            <MapPin className="size-3.5" aria-hidden /> {city ?? t.city}
          </span>
        </div>

        <dl className="mt-4 grid grid-cols-3 divide-x-2 divide-surface rounded-2xl bg-surface-2">
          {rates.map((r) => (
            <div key={r.label} className="flex min-w-0 flex-col-reverse justify-end gap-1 px-3 py-3">
              <dt className="truncate text-xs font-medium text-muted">{r.label}</dt>
              <dd className="truncate font-mono text-sm font-semibold">{r.paisa === null ? "-" : formatPkr(r.paisa)}</dd>
            </div>
          ))}
        </dl>

        {ig && (
          <p className="mt-4 text-sm text-muted">
            <span className="font-mono font-semibold text-fg">{formatCompact(ig.followers_count)}</span> {all.ig.followers}
          </p>
        )}
      </div>
    </section>
  );
}
