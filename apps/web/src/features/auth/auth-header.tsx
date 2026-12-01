"use client";

import Link from "next/link";
import { Logo } from "@/components/layout/logo";
import { LangSwitch, ThemeToggle } from "@/components/layout/prefs-controls";
import { useCopy } from "@/components/providers";

export function AuthHeader() {
  const t = useCopy().auth;
  return (
    <header className="mx-auto flex w-full max-w-6xl items-center justify-between gap-3 px-4 py-4 md:px-8 md:py-6">
      <Link href="/" aria-label={t.home} className="text-2xl md:text-[28px]">
        <Logo />
      </Link>
      <div className="flex items-center gap-1">
        <LangSwitch />
        <ThemeToggle />
      </div>
    </header>
  );
}
