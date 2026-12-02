"use client";

import { SearchX } from "lucide-react";
import Link from "next/link";
import { SiteNav } from "@/components/layout/site-nav";
import { useCopy } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";

/** `/c/<unknown or hidden username>`: a clear dead end with a way back. */
export default function CreatorNotFound() {
  const t = useCopy().mediaKit;
  return (
    <>
      <SiteNav anchorBase="/" />
      <main id="main" tabIndex={-1} className="outline-none grid min-h-dvh place-items-center px-4 pb-16 pt-28">
        <div className="box mx-auto w-full max-w-lg rounded-3xl p-6 text-center md:p-8">
          <span className="mx-auto grid size-14 place-items-center rounded-full bg-surface-2 text-accent-text" aria-hidden>
            <SearchX className="size-7" />
          </span>
          <h1 className="mt-5 font-display text-2xl font-extrabold tracking-[-0.03em] md:text-3xl">{t.notFoundTitle}</h1>
          <p className="mx-auto mt-2 max-w-sm leading-relaxed text-muted">{t.notFoundBody}</p>
          <div className="mt-7 flex justify-center">
            <Link href="/" className={buttonClasses("volt", "sm")}>
              {t.notFoundHome}
            </Link>
          </div>
        </div>
      </main>
    </>
  );
}
