"use client";

import { ArrowRight, BadgeCheck, Compass, Handshake, RefreshCw, Send, Store, Users, Zap } from "lucide-react";
import Link from "next/link";
import { displayName, useMe } from "@/components/app/me-context";
import { EmptyState, PageHeader, Panel } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { BUY_SPARKS_HREF } from "@/features/billing/links";
import { PurchaseLink } from "@/features/billing/purchases";
import { useOptions } from "@/features/creator/api";
import { DealsPreview } from "@/features/deals/dashboard-deals";
import { fmt } from "@/i18n/format";
import { fmtNode } from "@/i18n/format-node";
import type { CreatorPage, DealPage, Me, Options } from "@/lib/api/types";
import { formatPkr } from "@/lib/money";
import { formatKarachiDate } from "@/lib/numbers";
import { activeBrandPass, BRAND_PASS_HREF, brandPassProduct, useCreators } from "./api";
import { CreatorCompactCard } from "./creator-card";
import { RECOMMENDED_QUERY } from "./filters";

/** A brand profile creators can judge: website, Instagram, city and industry filled in. */
function profileComplete(me: Me): boolean {
  const p = me.brand_profile;
  return Boolean(p?.website && p.instagram_handle && p.city && p.industry);
}

/**
 * /brand (SPEC §12): Sparks and the buy CTA, recommended creators, offers waiting for a reply (with
 * countdowns), active deals and recommended creators. On phones: Sparks, offers, deals, recommended
 * creators, Brand Pass, profile.
 */
export function BrandDashboard({
  initialRecommended,
  initialOptions,
  initialOffers,
  initialActive,
}: {
  initialRecommended: CreatorPage | null;
  initialOptions: Options | null;
  initialOffers: DealPage | null;
  initialActive: DealPage | null;
}) {
  const me = useMe();
  const { t: all } = usePrefs();
  const t = all.brandHome;
  const verified = Boolean(me.user.email_verified_at);
  const options = useOptions(initialOptions);

  return (
    <>
      <PageHeader
        title={fmt(t.title, { name: displayName(me) })}
        sub={t.sub}
        actions={
          <Link href="/brand/discover" className={buttonClasses("volt", "sm")}>
            <Compass className="size-4" aria-hidden /> {t.offersEmptyCta}
          </Link>
        }
      />

      {/* Feed on the left, the wallet rail on the right; the rail stays in view while the feed scrolls. */}
      <div
        data-impeccable-ignore="first-viewport-column-overflow"
        className="flex flex-col gap-6 xl:grid xl:grid-cols-[minmax(0,1fr)_22rem] xl:items-start"
      >
        <div className="contents xl:flex xl:flex-col xl:gap-6">
          <DealsPreview
            side="brand"
            group="offers"
            initial={initialOffers}
            title={t.offersTitle}
            className="order-2 xl:order-none"
            empty={
              <EmptyState
                icon={<Send />}
                title={t.offersEmptyTitle}
                body={verified ? t.offersEmptyBody : `${t.offersEmptyBody} ${t.verifyNote}`}
              />
            }
          />

          <DealsPreview
            side="brand"
            group="active"
            initial={initialActive}
            title={t.dealsTitle}
            className="order-3 xl:order-none"
            empty={<EmptyState icon={<Handshake />} title={t.dealsEmptyTitle} body={t.dealsEmptyBody} />}
          />

          <Recommended initial={initialRecommended} options={options.data} className="order-4 xl:order-none" />
        </div>

        <div className="contents xl:sticky xl:top-24 xl:flex xl:flex-col xl:gap-6">
          <section className="order-1 rounded-3xl border-2 border-ink bg-volt p-6 text-ink shadow-[4px_4px_0_0_var(--pop-shadow)] xl:order-none">
            <h2 className="flex items-center gap-2 font-display text-lg font-bold tracking-tight">
              <Zap className="size-5 fill-ink" aria-hidden /> {t.sparksTitle}
            </h2>
            <p className="mt-3 font-mono text-5xl font-semibold tabular-nums leading-none tracking-tight">
              {me.wallet.sparks.toLocaleString("en-PK")}
            </p>
            <p className="mt-4 text-sm leading-relaxed">{t.sparksBody}</p>
            <PurchaseLink
              href={BUY_SPARKS_HREF}
              className="mt-6 inline-flex h-11 w-full items-center justify-center gap-2 rounded-full border-2 border-ink bg-ink px-5 font-display font-bold tracking-tight text-cream transition-transform duration-150 hover:-translate-y-0.5"
              soonClassName="mt-6 w-full justify-center"
            >
              {t.buy} <ArrowRight className="size-4" strokeWidth={2.5} aria-hidden />
            </PurchaseLink>
          </section>

          <PassPanel options={options.data} className="order-5 xl:order-none" />

          {!profileComplete(me) && (
            <Panel className="order-6 xl:order-none">
              <h2 className="flex items-center gap-2 font-display text-lg font-bold tracking-tight">
                <Store className="size-5 text-accent-text" aria-hidden /> {t.profileTitle}
              </h2>
              <p className="mt-2 text-sm leading-relaxed text-muted">{t.profileBody}</p>
              <Link href="/brand/profile" className={buttonClasses("outline", "sm", "mt-5")}>
                {t.profileCta}
              </Link>
            </Panel>
          )}
        </div>
      </div>
    </>
  );
}

function Recommended({
  initial,
  options,
  className,
}: {
  initial: CreatorPage | null;
  options: Options | undefined;
  className?: string;
}) {
  const { t: all } = usePrefs();
  const t = all.brandHome;
  const creators = useCreators(RECOMMENDED_QUERY, initial ?? undefined);

  return (
    <Panel className={className}>
      <div className="flex flex-wrap items-end justify-between gap-x-4 gap-y-2">
        <div>
          <h2 className="font-display text-lg font-bold tracking-tight">{t.recommendedTitle}</h2>
          <p className="mt-1 text-sm text-muted">{t.recommendedSub}</p>
        </div>
        <Link
          href="/brand/discover"
          className="tap-target relative inline-flex h-10 items-center gap-1.5 rounded-full px-1 text-sm font-semibold text-accent-text underline-offset-4 hover:underline"
        >
          {t.recommendedAll} <ArrowRight className="size-4" aria-hidden />
        </Link>
      </div>

      <div className="@container mt-4">
        {creators.isPending ? (
          <ul className="grid gap-3 @xl:grid-cols-2 @4xl:grid-cols-3" aria-hidden>
            {[0, 1, 2, 3, 4, 5].map((i) => (
              <li key={i} className="flex h-[78px] items-center gap-3 rounded-2xl border-2 border-line p-3 motion-safe:animate-pulse">
                <span className="size-12 rounded-full bg-surface-2" />
                <span className="flex-1 space-y-2">
                  <span className="block h-3.5 w-2/3 rounded-full bg-surface-2" />
                  <span className="block h-3 w-1/2 rounded-full bg-surface-2" />
                </span>
              </li>
            ))}
          </ul>
        ) : creators.isError ? (
          <Alert
            tone="error"
            title={t.recommendedError}
            action={
              <button type="button" onClick={() => creators.refetch()} className={buttonClasses("outline", "sm")}>
                <RefreshCw className="size-4" aria-hidden /> {all.common.retry}
              </button>
            }
          />
        ) : creators.data.items.length === 0 ? (
          <EmptyState icon={<Users />} title={t.recommendedEmptyTitle} body={t.recommendedEmptyBody} />
        ) : (
          <ul className="grid gap-3 @xl:grid-cols-2 @4xl:grid-cols-3">
            {creators.data.items.map((c) => (
              <CreatorCompactCard key={c.username} creator={c} options={options} />
            ))}
          </ul>
        )}
      </div>
    </Panel>
  );
}

function PassPanel({ options, className }: { options: Options | undefined; className?: string }) {
  const me = useMe();
  const { t: all } = usePrefs();
  const t = all.brandHome;
  const pass = activeBrandPass(me);
  const product = brandPassProduct(options);

  return (
    <Panel className={className}>
      <h2 className="flex items-center gap-2 font-display text-lg font-bold tracking-tight">
        <BadgeCheck className="size-5 text-accent-text" aria-hidden /> {t.passTitle}
      </h2>
      {pass ? (
        <p className="mt-2 text-sm leading-relaxed text-muted">
          {fmt(t.passActive, { date: formatKarachiDate(pass.ends_at) })}
        </p>
      ) : (
        <>
          <p className="mt-2 text-sm leading-relaxed text-muted">{t.passInactive}</p>
          {product && (
            <p className="mt-3 text-sm font-semibold">
              {fmtNode(product.days ? all.pass.price : "{price}", {
                price: <span className="font-mono">{formatPkr(product.price_paisa)}</span>,
                days: product.days ?? "",
              })}
            </p>
          )}
          <PurchaseLink href={BRAND_PASS_HREF} className={buttonClasses("outline", "sm", "mt-5")} soonClassName="mt-5 text-muted">
            {t.passCta} <ArrowRight className="size-4" aria-hidden />
          </PurchaseLink>
        </>
      )}
    </Panel>
  );
}
