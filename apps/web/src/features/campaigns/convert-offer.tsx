"use client";

import { ArrowLeft, SearchX } from "lucide-react";
import Link from "next/link";
import { EmptyState, PageHeader, Panel } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";
import { OfferComposer } from "@/features/deals/offer-composer";
import type { Application, Campaign, Options } from "@/lib/api/types";
import { offerDeadlineFrom } from "./labels";

/**
 * /brand/campaigns/[id]/offer?application=… (C7): the offer composer for one applicant, prefilled
 * from the campaign (title, brief, deliverables, compensation, the budget as the amount, the product
 * details and the deadline). It posts to `POST /applications/{id}/offer`; on 201 the brand lands in the deal room.
 */
export function ConvertOffer({
  campaign,
  application,
  initialOptions,
  today,
}: {
  campaign: Campaign;
  application: Application;
  initialOptions: Options | null;
  today: string;
}) {
  const c = application.creator;
  const username = c.username ?? "";
  return (
    <OfferComposer
      creator={{
        username,
        display_name: c.display_name || `@${username}`,
        profile_picture_url: c.profile_picture_url,
        realness: c.realness,
        paid_only: c.paid_only,
        rates: c.rates,
      }}
      initialOptions={initialOptions}
      today={today}
      prefill={{
        title: campaign.title,
        brief: campaign.description,
        deliverables: campaign.deliverables,
        compensation: campaign.compensation,
        amountPaisa: campaign.budget_per_creator_paisa,
        productDetails: campaign.product_details,
        deadline: offerDeadlineFrom(campaign.deadline, today),
      }}
      source={{ applicationId: application.id, campaignId: campaign.id, campaignTitle: campaign.title }}
    />
  );
}

/** The application isn't open any more (answered, or not this brand's), so there's nothing to offer on. */
export function ConvertGone({ campaignId }: { campaignId: string }) {
  const t = usePrefs().t.convert;
  return (
    <div className="mx-auto max-w-3xl">
      <PageHeader title={usePrefs().t.offer.title} />
      <Panel>
        <EmptyState
          icon={<SearchX />}
          title={t.goneTitle}
          body={t.goneBody}
          action={
            <Link href={`/brand/campaigns/${campaignId}`} className={buttonClasses("volt", "sm")}>
              <ArrowLeft className="size-4" aria-hidden /> {t.back}
            </Link>
          }
        />
      </Panel>
    </div>
  );
}
