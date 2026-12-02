"use client";

import { ArrowLeft, MailWarning, SearchX, Send } from "lucide-react";
import Link from "next/link";
import { useSyncExternalStore } from "react";
import { useMe } from "@/components/app/me-context";
import { EmptyState, Panel } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";
import { Avatar } from "@/features/creator/avatar";
import { MediaKitView } from "@/features/media-kit/media-kit-view";
import { fmtNode } from "@/i18n/format-node";
import type { Options, PublicCreator } from "@/lib/api/types";
import { formatPkr } from "@/lib/money";
import { offerHref } from "./api";
import { lowestRate } from "./creator-card";
import { LAST_SEARCH_KEY } from "./filters";

const noSubscribe = () => () => {};

/** "Back to Discover" with the brand's last search (sessionStorage), or plain Discover on the server. */
function useDiscoverHref(): string {
  return useSyncExternalStore(
    noSubscribe,
    () => {
      try {
        const qs = sessionStorage.getItem(LAST_SEARCH_KEY);
        return qs ? `/brand/discover?${qs}` : "/brand/discover";
      } catch {
        return "/brand/discover";
      }
    },
    () => "/brand/discover",
  );
}

function BackLink() {
  const t = usePrefs().t.brandCreator;
  const href = useDiscoverHref();
  return (
    <Link
      href={href}
      className="tap-target relative mb-5 inline-flex h-10 items-center gap-2 rounded-full pr-3 text-sm font-semibold text-muted transition-colors hover:text-fg"
    >
      <ArrowLeft className="size-4" aria-hidden /> {t.back}
    </Link>
  );
}

/**
 * /brand/creators/[username]: the media kit inside the app (rates included, since the viewer is a
 * brand) with a "Send offer" bar that stays in reach while scrolling.
 */
export function BrandCreatorView({ creator, options }: { creator: PublicCreator; options: Options | null }) {
  const me = useMe();
  const t = usePrefs().t.brandCreator;
  const verified = Boolean(me.user.email_verified_at);
  const from = lowestRate(creator.rates);

  return (
    <>
      <BackLink />
      <MediaKitView creator={creator} viewer="brand" options={options} layout="app" />

      <div className="sticky bottom-[calc(6rem+env(safe-area-inset-bottom))] z-20 mt-6 lg:bottom-6">
        <div className="mx-auto flex max-w-2xl items-center gap-3 rounded-full border-2 border-ink bg-surface p-2 pl-2.5 shadow-[4px_4px_0_0_var(--pop-shadow)]">
          <Avatar
            src={creator.profile_picture_url}
            name={creator.display_name || creator.username}
            className="size-11 text-lg"
          />
          <div className="min-w-0 flex-1">
            <p className="truncate font-semibold leading-tight">{creator.display_name}</p>
            {verified ? (
              <p className="truncate text-sm text-muted">
                {from === null
                  ? t.askRate
                  : fmtNode(t.from, { amount: <span className="font-mono font-semibold text-fg">{formatPkr(from)}</span> })}
              </p>
            ) : (
              <p className="flex min-w-0 items-center gap-1.5 text-sm text-muted">
                <MailWarning className="size-3.5 shrink-0" aria-hidden />
                <span className="truncate">{t.verifyNote}</span>
              </p>
            )}
          </div>
          <Link href={offerHref(creator.username)} className={buttonClasses("volt", "md", "shrink-0 px-5")}>
            <Send className="size-[18px]" aria-hidden /> {t.sendOffer}
          </Link>
        </div>
      </div>
    </>
  );
}

/** Unknown, suspended or not-yet-onboarded username, inside the shell. */
export function BrandCreatorNotFound() {
  const t = usePrefs().t.brandCreator;
  return (
    <>
      <BackLink />
      <Panel>
        <EmptyState
          icon={<SearchX />}
          titleAs="h1"
          title={t.notFoundTitle}
          body={t.notFoundBody}
          action={
            <Link href="/brand/discover" className={buttonClasses("volt", "sm")}>
              {t.back}
            </Link>
          }
        />
      </Panel>
    </>
  );
}
