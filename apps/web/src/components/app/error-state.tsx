"use client";

import { RefreshCw, ServerCrash } from "lucide-react";
import Link from "next/link";
import { useCopy } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";

/** Fallback when a page (or the signed-in shell itself) can't load, usually because the API is down. */
export function ErrorState({ retry }: { retry: () => void }) {
  const t = useCopy().appError;
  return (
    <div role="alert" className="box mx-auto max-w-lg rounded-3xl p-6 text-center md:p-8">
      <span className="mx-auto grid size-14 place-items-center rounded-full bg-surface-2 text-accent-text" aria-hidden>
        <ServerCrash className="size-7" />
      </span>
      <h1 className="mt-5 font-display text-2xl font-extrabold tracking-[-0.03em] md:text-3xl">{t.title}</h1>
      <p className="mx-auto mt-2 max-w-sm leading-relaxed text-muted">{t.body}</p>
      <div className="mt-7 flex flex-wrap justify-center gap-3">
        <button type="button" onClick={retry} className={buttonClasses("volt", "sm")}>
          <RefreshCw className="size-4" aria-hidden /> {t.retry}
        </button>
        <Link href="/" className={buttonClasses("outline", "sm")}>
          {t.home}
        </Link>
      </div>
    </div>
  );
}
