"use client";

import { ArrowLeft, CalendarDays, Layers, Lock, LockOpen, MapPin, PencilLine, Users, Wallet } from "lucide-react";
import Link from "next/link";
import { useState, type ReactNode } from "react";
import { useMe } from "@/components/app/me-context";
import { usePrefs } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { Sticker } from "@/components/ui/sticker";
import { activeBrandPass, brandPassProduct } from "@/features/brand/api";
import { PassUpsell } from "@/features/brand/pass-upsell";
import { useOptions } from "@/features/creator/api";
import { fmtNode } from "@/i18n/format-node";
import { ApiError } from "@/lib/api/client";
import { problemMessage } from "@/lib/api/problem";
import type { ApplicationPage, ApplicationStatus, Campaign, Options } from "@/lib/api/types";
import { formatKarachiDate } from "@/lib/numbers";
import { useCampaign, useUpdateCampaign } from "./api";
import { Applicants } from "./applicants";
import { Brief } from "./brief";
import { CampaignForm } from "./campaign-form";
import { ApplyBy, CampaignPay, CampaignStatusChip, campaignPlace, useDeliverablesLine } from "./labels";

type Editing = false | "edit" | "reopen";

/**
 * /brand/campaigns/[id] (SPEC §12): the campaign at a glance with Edit and Close / Reopen, then the
 * applicants (the work this page is for, a grid of cards that gains columns with the width) beside the
 * sticky brief. Editing swaps the page body for the form in place; reopening past the deadline goes
 * through the form so a new date comes with it.
 */
export function BrandCampaignView({
  initialCampaign,
  initialTab,
  initialApplications,
  initialOptions,
  today,
}: {
  initialCampaign: Campaign;
  initialTab: ApplicationStatus;
  initialApplications: ApplicationPage | null;
  initialOptions: Options | null;
  today: string;
}) {
  const me = useMe();
  const { t: all, lang } = usePrefs();
  const t = all.brandCampaign;
  const query = useCampaign(initialCampaign.id, initialCampaign);
  const campaign = query.data ?? initialCampaign;
  const options = useOptions(initialOptions);
  const update = useUpdateCampaign(campaign.id);
  const [editing, setEditing] = useState<Editing>(false);
  const [saved, setSaved] = useState<string | null>(null);
  const hasPass = Boolean(activeBrandPass(me));
  const place = campaignPlace(campaign, options.data, lang, all.campaign.anyCity);
  const deliverables = useDeliverablesLine(campaign.deliverables, options.data);
  const counts = campaign.applicant_counts;
  const total = counts ? counts.pending + counts.shortlisted + counts.rejected + counts.converted : 0;
  const closed = campaign.status === "closed";
  const code = update.error instanceof ApiError ? update.error.code : null;

  function close() {
    setSaved(null);
    update.mutate({ status: "closed" }, { onSuccess: () => setSaved(t.closedDone) });
  }

  function reopen() {
    setSaved(null);
    update.reset();
    // Past its deadline, a campaign reopens only with a new date: pick it in the form.
    if (campaign.deadline <= today) {
      setEditing("reopen");
      return;
    }
    update.mutate({ status: "open" }, { onSuccess: () => setSaved(t.reopenedDone) });
  }

  function finishEdit(next: Campaign) {
    setSaved(editing === "reopen" ? t.reopenedDone : next === campaign ? null : t.savedDone);
    setEditing(false);
    window.scrollTo({ top: 0, behavior: window.matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" });
  }

  return (
    <>
      <Link
        href="/brand/campaigns"
        className="tap-target relative mb-5 inline-flex h-10 items-center gap-2 rounded-full pr-3 text-sm font-semibold text-muted transition-colors hover:text-fg"
      >
        <ArrowLeft className="size-4" aria-hidden /> {t.back}
      </Link>

      <header className="box @container rounded-[32px] p-5 md:p-7">
        <div className="flex flex-col gap-5 @3xl:flex-row @3xl:items-start @3xl:justify-between">
          <div className="min-w-0">
            <h1 className="font-display text-3xl font-extrabold leading-[1.05] tracking-[-0.04em] [overflow-wrap:anywhere] md:text-4xl">
              {campaign.title}
            </h1>
            <div className="mt-3 flex flex-wrap items-center gap-x-3 gap-y-2 text-sm text-muted">
              <CampaignStatusChip campaign={campaign} />
              <Sticker color="cream" rotate={-2}>
                {place.niche}
              </Sticker>
              <span className="inline-flex items-center gap-1 font-medium">
                <MapPin className="size-4" aria-hidden /> {place.city}
              </span>
              <span>{fmtNode(t.posted, { date: <span className="font-mono">{formatKarachiDate(campaign.created_at)}</span> })}</span>
            </div>
          </div>
          {!editing && (
            <div className="flex shrink-0 flex-wrap gap-2">
              <button
                type="button"
                onClick={() => {
                  setSaved(null);
                  update.reset();
                  setEditing("edit");
                }}
                disabled={closed}
                className={buttonClasses("outline", "sm")}
              >
                <PencilLine className="size-4" aria-hidden /> {t.edit}
              </button>
              {closed ? (
                <button type="button" onClick={reopen} disabled={update.isPending} className={buttonClasses("volt", "sm")}>
                  <LockOpen className="size-4" aria-hidden /> {update.isPending ? t.working : t.reopen}
                </button>
              ) : (
                <button type="button" onClick={close} disabled={update.isPending} className={buttonClasses("ghost", "sm")}>
                  <Lock className="size-4" aria-hidden /> {update.isPending ? t.working : t.close}
                </button>
              )}
            </div>
          )}
        </div>

        <dl className="@container mt-6 grid gap-3 @md:grid-cols-2 @4xl:grid-cols-4">
          <Fact icon={<Wallet />} label={t.pay}>
            <CampaignPay campaign={campaign} />
            <span className="block text-xs font-normal text-muted">
              {all.deal.compensation[campaign.compensation] ?? campaign.compensation}
            </span>
          </Fact>
          <Fact icon={<Layers />} label={all.campaign.deliverablesTitle}>
            {deliverables}
          </Fact>
          <Fact icon={<CalendarDays />} label={t.deadline}>
            <ApplyBy deadline={campaign.deadline} isOpen={campaign.is_open} status={campaign.status} label="closes" className="font-normal" />
          </Fact>
          <Fact icon={<Users />} label={t.applicants}>
            <span className="font-mono">{total}</span>
            {counts && counts.pending > 0 && (
              <span className="ml-2 text-sm font-normal text-muted">
                {fmtNode(t.waiting, { n: <span className="font-mono">{counts.pending}</span> })}
              </span>
            )}
          </Fact>
        </dl>

        {closed && !editing && <p className="mt-4 text-sm text-muted">{t.closedNote}</p>}
      </header>

      <div aria-live="polite" className="mt-4 space-y-4 empty:hidden">
        {saved && <Alert tone="success">{saved}</Alert>}
        {code === "pass_required" && (
          <PassUpsell
            variant="required"
            product={brandPassProduct(options.data)}
            title={all.campaignUpsell.reopenTitle}
            body={all.campaignUpsell.body}
          />
        )}
        {update.isError && code !== "pass_required" && !editing && (
          <Alert>{code === "invalid_state" ? all.campaignForm.closedMeanwhile : problemMessage(update.error, all)}</Alert>
        )}
      </div>

      {editing ? (
        <div className="mt-6">
          <h2 className="mb-4 font-display text-2xl font-extrabold tracking-[-0.03em]">
            {editing === "reopen" ? t.reopenTitle : t.editTitle}
          </h2>
          {editing === "reopen" && !hasPass && (
            <PassUpsell
              variant="required"
              product={brandPassProduct(options.data)}
              title={all.campaignUpsell.reopenTitle}
              body={all.campaignUpsell.body}
              className="mb-6"
            />
          )}
          <CampaignForm
            mode="edit"
            campaign={campaign}
            reopen={editing === "reopen"}
            options={options.data}
            today={today}
            onDone={finishEdit}
            onCancel={() => setEditing(false)}
          />
        </div>
      ) : (
        <div className="mt-6 grid gap-6 xl:grid-cols-[minmax(0,1fr)_22rem] xl:items-start 2xl:grid-cols-[minmax(0,1fr)_26rem]">
          <Applicants campaign={campaign} initialTab={initialTab} initialData={initialApplications} options={options.data} />
          <Brief campaign={campaign} options={options.data} className="xl:sticky xl:top-24" />
        </div>
      )}
    </>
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
