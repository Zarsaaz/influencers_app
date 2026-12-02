"use client";

import { Film, Heart, Image as ImageIcon, Images, MessageCircle, type LucideIcon } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useCopy } from "@/components/providers";
import { fmt } from "@/i18n/format";
import type { IgMedia } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatCompact, formatCount } from "@/lib/numbers";
import { safeExternalHref } from "@/lib/safe-url";

const TYPE_ICON: Record<string, LucideIcon> = {
  VIDEO: Film,
  CAROUSEL_ALBUM: Images,
  IMAGE: ImageIcon,
};

// Solid fills for tiles whose thumbnail is missing or broken (ink icon on top, AA in both themes).
const FILLS = ["bg-lilac", "bg-chai", "bg-pink", "bg-volt", "bg-cream"];

/** The caption as alt text: one line, at most ~120 characters (empty when the post has none). */
function shortCaption(caption: string | null): string {
  const text = caption?.replace(/\s+/g, " ").trim() ?? "";
  return text.length > 120 ? `${text.slice(0, 117).trimEnd()}…` : text;
}

/** Recent posts as square tiles linking to Instagram. Broken thumbnails become solid tiles. */
export function MediaGrid({ media }: { media: IgMedia[] }) {
  const t = useCopy().mediaKit;
  if (!media.length) {
    return <p className="rounded-2xl border-2 border-dashed border-line px-5 py-8 text-sm text-muted">{t.mediaEmpty}</p>;
  }
  return (
    <ul className="grid grid-cols-2 gap-3 @md:grid-cols-3 @3xl:grid-cols-4">
      {media.map((m, i) => (
        <MediaTile key={m.id} media={m} fill={FILLS[i % FILLS.length] ?? "bg-lilac"} />
      ))}
    </ul>
  );
}

function MediaTile({ media, fill }: { media: IgMedia; fill: string }) {
  const t = useCopy().mediaKit;
  const [failed, setFailed] = useState(false);
  const ref = useRef<HTMLImageElement>(null);
  const Icon = TYPE_ICON[media.media_type] ?? ImageIcon;
  const typeLabel = t.mediaTypes[media.media_type] ?? t.mediaTypes.IMAGE ?? media.media_type;
  const showImage = Boolean(media.thumbnail_url) && !failed;

  // A thumbnail that failed before hydration never reaches React's onError: check once on mount.
  useEffect(() => {
    const img = ref.current;
    if (img && img.complete && img.naturalWidth === 0) setFailed(true);
  }, []);

  const caption = shortCaption(media.caption);
  const label = [
    t.openPost,
    caption,
    typeLabel,
    fmt(t.likes, { n: formatCount(media.like_count) }),
    fmt(t.comments, { n: formatCount(media.comments_count) }),
  ]
    .filter(Boolean)
    .join(", ");

  return (
    <li>
      <a
        href={safeExternalHref(media.permalink) ?? undefined}
        target="_blank"
        rel="noopener noreferrer"
        aria-label={label}
        className={cn(
          "group relative block aspect-square overflow-hidden rounded-2xl border-2 border-ink",
          "transition-transform duration-200 ease-out hover:-translate-y-1",
          showImage ? "bg-surface-2" : fill,
        )}
      >
        {showImage ? (
          // eslint-disable-next-line @next/next/no-img-element
          <img
            ref={ref}
            src={media.thumbnail_url ?? undefined}
            alt={caption}
            loading="lazy"
            decoding="async"
            referrerPolicy="no-referrer"
            onError={() => setFailed(true)}
            className="size-full object-cover"
          />
        ) : (
          <span className="absolute inset-0 grid place-items-center text-ink" aria-hidden>
            <Icon className="size-10" strokeWidth={1.75} />
          </span>
        )}

        {showImage && media.media_type !== "IMAGE" && (
          <span className="absolute right-2 top-2 grid size-7 place-items-center rounded-full bg-ink text-cream" aria-hidden>
            <Icon className="size-4" />
          </span>
        )}

        <span
          aria-hidden
          className="absolute bottom-2 left-2 inline-flex items-center gap-2.5 rounded-full bg-ink px-2.5 py-1 font-mono text-xs font-semibold text-cream"
        >
          <span className="inline-flex items-center gap-1">
            <Heart className="size-3.5" /> {formatCompact(media.like_count)}
          </span>
          <span className="inline-flex items-center gap-1">
            <MessageCircle className="size-3.5" /> {formatCompact(media.comments_count)}
          </span>
        </span>
      </a>
    </li>
  );
}
