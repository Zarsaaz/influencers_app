"use client";

import { MailWarning } from "lucide-react";
import { useCopy } from "@/components/providers";
import { useResendVerification } from "@/features/auth/use-resend-verification";
import { fmt } from "@/i18n/format";
import { problemMessage } from "@/lib/api/problem";

/** Shown on every app page until a brand verifies its email (offers, buying and campaigns need it). */
export function VerifyBanner({ email }: { email: string }) {
  const all = useCopy();
  const t = all.shell;
  const resend = useResendVerification();

  return (
    <div className="mb-1 rounded-3xl border-2 border-ink bg-chai text-ink shadow-[4px_4px_0_0_var(--pop-shadow)]">
      <div className="flex flex-col gap-3 px-4 py-3 sm:flex-row sm:items-center md:px-5">
        <MailWarning className="hidden size-5 shrink-0 sm:block" aria-hidden />
        <div className="flex-1 text-sm font-medium leading-relaxed">
          <p>{fmt(t.unverifiedBody, { email })}</p>
          <p role="alert" className="empty:hidden">
            {resend.isError && <span className="mt-1 block font-semibold">{problemMessage(resend.error, all)}</span>}
          </p>
        </div>
        <div aria-live="polite" className="shrink-0">
          {resend.isSuccess ? (
            <p className="text-sm font-semibold">{t.unverifiedSent}</p>
          ) : (
            <button
              type="button"
              onClick={() => resend.mutate()}
              disabled={resend.isPending}
              className="tap-target relative h-10 rounded-full border-2 border-ink bg-ink px-4 text-sm font-semibold text-cream transition-transform duration-150 hover:-translate-y-0.5 disabled:opacity-70"
            >
              {resend.isPending ? t.unverifiedSending : t.unverifiedResend}
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
