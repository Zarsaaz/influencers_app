"use client";

import { ArrowLeft, SearchX } from "lucide-react";
import Link from "next/link";
import { useMe } from "@/components/app/me-context";
import { EmptyState, PageHeader, Panel } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";
import { activeBrandPass, brandPassProduct } from "@/features/brand/api";
import { PassUpsell } from "@/features/brand/pass-upsell";
import { useOptions } from "@/features/creator/api";
import type { Options } from "@/lib/api/types";
import { CampaignForm } from "./campaign-form";

function BackLink({ href, label }: { href: string; label: string }) {
  return (
    <Link
      href={href}
      className="tap-target relative mb-5 inline-flex h-10 items-center gap-2 rounded-full pr-3 text-sm font-semibold text-muted transition-colors hover:text-fg"
    >
      <ArrowLeft className="size-4" aria-hidden /> {label}
    </Link>
  );
}

/**
 * /brand/campaigns/new (SPEC §12): the form across the page with a live preview of the card creators
 * will see (from xl, see `CampaignForm`). Without a Brand Pass the page explains what the
 * pass unlocks instead (the API would answer 403 `pass_required` anyway).
 */
export function NewCampaignView({ initialOptions, today }: { initialOptions: Options | null; today: string }) {
  const me = useMe();
  const { t: all } = usePrefs();
  const t = all.campaignForm;
  const options = useOptions(initialOptions);
  const hasPass = Boolean(activeBrandPass(me));

  return (
    <>
      <BackLink href="/brand/campaigns" label={all.brandCampaign.back} />
      <PageHeader title={t.title} sub={t.sub} />
      {hasPass ? (
        <CampaignForm mode="create" options={options.data} today={today} />
      ) : (
        <PassUpsell
          variant="required"
          product={brandPassProduct(options.data)}
          title={all.campaignUpsell.title}
          body={all.campaignUpsell.body}
          live={false}
        />
      )}
    </>
  );
}

/** Unknown id, another brand's campaign, or (creators) one that closed before they applied. */
export function CampaignNotFound({ side }: { side: "brand" | "creator" }) {
  const { t: all } = usePrefs();
  const t = all.campaignMissing;
  const back = side === "brand" ? all.brandCampaign.back : all.creatorCampaign.back;
  return (
    <>
      <BackLink href={`/${side}/campaigns`} label={back} />
      <Panel>
        <EmptyState
          icon={<SearchX />}
          titleAs="h1"
          title={t.title}
          body={side === "brand" ? t.bodyBrand : t.bodyCreator}
          action={
            <Link href={`/${side}/campaigns`} className={buttonClasses("volt", "sm")}>
              {back}
            </Link>
          }
        />
      </Panel>
    </>
  );
}
