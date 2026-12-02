"use client";

import { ArrowUpRight, Check, Copy } from "lucide-react";
import Link from "next/link";
import { useState } from "react";
import { useMe } from "@/components/app/me-context";
import { PageHeader, Panel } from "@/components/app/page-parts";
import { useCopy } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";
import type { Options } from "@/lib/api/types";
import { EmailPanel } from "./email-panel";
import { ConnectedAccount, InstagramCard } from "./instagram-card";
import { ProfileForm } from "./profile-form";

/**
 * /creator/onboarding: the profile form across the page. From xl the connected account and a live
 * preview of the creator's card sit in a sticky column beside it; on phones the account comes first.
 */
export function OnboardingView({ options }: { options: Options | null }) {
  const t = useCopy().onboarding;
  return (
    <>
      <PageHeader title={t.title} sub={t.sub} />
      <ProfileForm mode="onboarding" initialOptions={options} side={<ConnectedAccount />} />
    </>
  );
}

/** /creator/profile: the same form, plus email, Instagram connection and the media kit link. */
export function ProfileView({ options, siteUrl }: { options: Options | null; siteUrl: string }) {
  const me = useMe();
  const t = useCopy().profilePage;
  const username = me.instagram?.username;

  return (
    <>
      <PageHeader
        title={t.title}
        sub={t.sub}
        actions={
          username && (
            <Link href={`/c/${username}`} className={buttonClasses("outline", "sm")}>
              {t.openKit} <ArrowUpRight className="size-4" aria-hidden />
            </Link>
          )
        }
      />
      <div className="grid gap-6 xl:grid-cols-[minmax(0,1fr)_22rem] xl:items-start">
        <ProfileForm mode="edit" initialOptions={options} />
        <div className="space-y-6">
          {username && <MediaKitLink url={`${siteUrl.replace(/\/$/, "")}/c/${username}`} />}
          <InstagramCard />
          <EmailPanel />
        </div>
      </div>
    </>
  );
}

function MediaKitLink({ url }: { url: string }) {
  const t = useCopy().profilePage;
  const [copied, setCopied] = useState(false);
  const display = url.replace(/^https?:\/\//, "");

  async function copy() {
    try {
      await navigator.clipboard.writeText(url);
      setCopied(true);
      setTimeout(() => setCopied(false), 2000);
    } catch {
      setCopied(false);
    }
  }

  return (
    <Panel title={t.mediaKitTitle}>
      <p className="-mt-2 text-sm leading-relaxed text-muted">{t.mediaKitBody}</p>
      <p className="mt-4 break-all rounded-2xl bg-surface-2 px-4 py-3 font-mono text-sm">{display}</p>
      <div className="mt-4 flex flex-wrap gap-3">
        <button type="button" onClick={copy} className={buttonClasses("volt", "sm")}>
          {copied ? <Check className="size-4" aria-hidden /> : <Copy className="size-4" aria-hidden />}
          {copied ? t.copied : t.copyLink}
        </button>
        <span className="sr-only" role="status">
          {copied ? t.copied : ""}
        </span>
      </div>
    </Panel>
  );
}
