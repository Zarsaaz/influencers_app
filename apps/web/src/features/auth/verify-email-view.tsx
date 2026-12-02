"use client";

import { useMutation, useQueryClient } from "@tanstack/react-query";
import { CircleCheck, Hourglass, LoaderCircle, MailWarning } from "lucide-react";
import Link from "next/link";
import { useEffect, type ReactNode } from "react";
import { useCopy } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { api, unwrap } from "@/lib/api/client";
import { hasCode, problemMessage } from "@/lib/api/problem";
import { useResendVerification } from "./use-resend-verification";

// Tokens are single use. React StrictMode runs effects twice in development, so remember
// the in-flight request per token and reuse it instead of sending the token a second time.
const attempts = new Map<string, Promise<unknown>>();
function verifyOnce(token: string) {
  let p = attempts.get(token);
  if (!p) {
    p = unwrap(api.POST("/api/v1/auth/verify-email", { body: { token } }));
    attempts.set(token, p);
  }
  return p;
}

export function VerifyEmailView({
  token,
  home,
  verified,
}: {
  token: string | null;
  /** The signed-in user's dashboard, or null when signed out. */
  home: string | null;
  /** The signed-in user's email is already verified. */
  verified: boolean;
}) {
  const all = useCopy();
  const t = all.auth.verify;
  const queryClient = useQueryClient();

  const verify = useMutation({
    mutationFn: verifyOnce,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ["me"] }),
  });
  const { mutate } = verify;

  useEffect(() => {
    if (token) mutate(token);
  }, [token, mutate]);

  // Already verified (e.g. an old link opened again): nothing to fix, say so.
  if (verify.isSuccess || (verified && (!token || verify.isError))) {
    return (
      <State
        icon={<CircleCheck />}
        tone="success"
        title={t.successTitle}
        body={home === "/creator" ? t.successBodyCreator : t.successBody}
      >
        <Link href={home ?? "/signin"} className={buttonClasses("volt", "md", "w-full")}>
          {home ? t.goDashboard : t.goSignin}
        </Link>
      </State>
    );
  }

  if (!token) {
    return (
      <State icon={<MailWarning />} title={t.missingTitle} body={t.missingBody}>
        <Resend home={home} />
      </State>
    );
  }

  if (verify.isError) {
    const expired = hasCode(verify.error, "invalid_token");
    return (
      <State
        icon={<Hourglass />}
        title={expired ? t.expiredTitle : problemMessage(verify.error, all)}
        body={expired ? t.expiredBody : undefined}
      >
        <Resend home={home} />
      </State>
    );
  }

  return (
    <div role="status" className="box flex flex-col items-center gap-4 p-10 text-center">
      <LoaderCircle className="size-8 animate-spin text-accent-text" aria-hidden />
      <h1 className="font-semibold">{t.verifying}</h1>
    </div>
  );
}

function State({
  icon,
  title,
  body,
  tone = "neutral",
  children,
}: {
  icon: ReactNode;
  title: string;
  body?: string;
  tone?: "neutral" | "success";
  children?: ReactNode;
}) {
  return (
    <section className="box p-6 text-center md:p-8">
      <span
        className={
          tone === "success"
            ? "mx-auto grid size-14 place-items-center rounded-full border-2 border-ink bg-volt text-ink [&>svg]:size-7"
            : "mx-auto grid size-14 place-items-center rounded-full bg-surface-2 text-accent-text [&>svg]:size-7"
        }
        aria-hidden
      >
        {icon}
      </span>
      <h1 className="mt-5 font-display text-3xl font-extrabold leading-[1.05] tracking-[-0.04em]">{title}</h1>
      {body && <p className="mx-auto mt-2 max-w-sm leading-relaxed text-muted">{body}</p>}
      {children && <div className="mt-7 text-left">{children}</div>}
    </section>
  );
}

/** Signed in: send a fresh link. Signed out: sign in first (resend needs a session). */
function Resend({ home }: { home: string | null }) {
  const all = useCopy();
  const t = all.auth.verify;
  const resend = useResendVerification();

  if (!home) {
    return (
      <div className="space-y-3 text-center">
        <p className="text-sm text-muted">{t.signinToResend}</p>
        <Link href="/signin?next=/verify-email" className={buttonClasses("volt", "md", "w-full")}>
          {t.goSignin}
        </Link>
      </div>
    );
  }

  return (
    <div className="space-y-3">
      {resend.isSuccess && <Alert tone="success">{t.resent}</Alert>}
      {resend.isError && <Alert tone="error">{problemMessage(resend.error, all)}</Alert>}
      <button
        type="button"
        onClick={() => resend.mutate()}
        disabled={resend.isPending || resend.isSuccess}
        className={buttonClasses("volt", "md", "w-full")}
      >
        {resend.isPending ? t.resending : t.resend}
      </button>
      <Link href={home} className={buttonClasses("ghost", "md", "w-full")}>
        {t.goDashboard}
      </Link>
    </div>
  );
}
