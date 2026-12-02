"use client";

import Link from "next/link";
import type { ReactNode } from "react";
import { Logo } from "@/components/layout/logo";
import { LangSwitch, ThemeToggle } from "@/components/layout/prefs-controls";
import { useCopy } from "@/components/providers";
import type { Me } from "@/lib/api/types";
import { roleHome } from "@/lib/auth/routes";
import { AccountMenu } from "./account-menu";
import { BellLink } from "./bell-link";
import { BottomNav } from "./bottom-nav";
import { MeProvider, useMe } from "./me-context";
import { navFor } from "./nav";
import { Sidebar } from "./sidebar";
import { SparksPill } from "./sparks-pill";
import { VerifyBanner } from "./verify-banner";

/** Signed-in frame: sidebar (desktop) or bottom tabs (phone), top bar, unverified-email banner. */
export function AppShell({ me, children }: { me: Me; children: ReactNode }) {
  return (
    <MeProvider me={me}>
      <Frame>{children}</Frame>
    </MeProvider>
  );
}

function Frame({ children }: { children: ReactNode }) {
  const me = useMe();
  const t = useCopy();
  const role = me.user.role;
  const home = roleHome(role);
  const items = navFor(role);
  const unverified = role === "brand" && !me.user.email_verified_at && Boolean(me.user.email);

  return (
    <div className="min-h-dvh">
      <Sidebar items={items} home={home} />

      <div className="lg:pl-64">
        <header className="sticky top-0 z-30 border-b-[length:var(--box-border)] border-line bg-bg">
          <div className="flex h-16 items-center gap-2 px-4 md:px-8">
            <Link href={home} aria-label={t.auth.home} className="text-2xl lg:hidden">
              <Logo />
            </Link>
            <div className="ml-auto flex items-center gap-1.5 sm:gap-2">
              {role === "brand" && <SparksPill sparks={me.wallet.sparks} />}
              <BellLink />
              <div className="hidden items-center gap-1 lg:flex">
                <LangSwitch pillId="lang-pill-top" />
                <ThemeToggle />
              </div>
              <AccountMenu me={me} />
            </div>
          </div>
        </header>

        {unverified && <VerifyBanner email={me.user.email ?? ""} />}

        <main id="main" tabIndex={-1} className="outline-none mx-auto max-w-6xl px-4 pb-28 pt-8 md:px-8 lg:pb-16">
          {children}
        </main>
      </div>

      <BottomNav items={items} />
    </div>
  );
}
