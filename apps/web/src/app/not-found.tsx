"use client";

import { Compass } from "lucide-react";
import Link from "next/link";
import { Logo } from "@/components/layout/logo";
import { useCopy } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";

export default function NotFound() {
  const all = useCopy();
  const t = all.notFound;
  return (
    <main id="main" tabIndex={-1} className="outline-none grid min-h-dvh place-items-center px-4 py-16">
      <div className="box mx-auto w-full max-w-lg rounded-3xl p-6 text-center md:p-8">
        <Link href="/" aria-label={all.auth.home} className="inline-block text-2xl">
          <Logo />
        </Link>
        <span className="mx-auto mt-6 grid size-14 place-items-center rounded-full bg-surface-2 text-accent-text" aria-hidden>
          <Compass className="size-7" />
        </span>
        <h1 className="mt-5 font-display text-2xl font-extrabold tracking-[-0.03em] md:text-3xl">{t.title}</h1>
        <p className="mx-auto mt-2 max-w-sm leading-relaxed text-muted">{t.body}</p>
        <div className="mt-7 flex flex-wrap justify-center gap-3">
          <Link href="/" className={buttonClasses("volt", "sm")}>
            {t.home}
          </Link>
        </div>
      </div>
    </main>
  );
}
