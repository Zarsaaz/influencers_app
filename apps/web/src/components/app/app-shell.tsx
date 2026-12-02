"use client";

import { useCallback, useState, type CSSProperties, type ReactNode } from "react";
import { useAdminStats } from "@/features/admin/api";
import type { Me } from "@/lib/api/types";
import { roleHome } from "@/lib/auth/routes";
import { SIDEBAR_COOKIE } from "@/lib/site";
import { BottomNav } from "./bottom-nav";
import { MeProvider, useMe, useShellMe } from "./me-context";
import { navFor } from "./nav";
import { Sidebar, type QueueCounts } from "./sidebar";
import { TopBar } from "./top-bar";
import { VerifyBanner } from "./verify-banner";

const ONE_YEAR = 60 * 60 * 24 * 365;

/**
 * Signed-in frame: sidebar (desktop) or a bottom dock (phone), the top bar, the unverified-email
 * banner, and the page. `sidebarCollapsed` comes from the `sidebar` cookie, read by the server
 * layout, so the first paint already has the viewer's choice (no flash, no layout shift).
 *
 * Width strategy: the content column takes all the width beside the sidebar. One gap (`--gap`)
 * spaces everything: the floating sidebar and top bar from the window edges and from each other,
 * and the page from the window's right edge, so panel edges line up with the top bar's.
 * Pages decide their own columns from there and never cap their width: dashboards add columns at 2xl,
 * long forms split into column groups beside a sticky side column (`form-layout.tsx`).
 */
export function AppShell({ me, sidebarCollapsed, children }: { me: Me; sidebarCollapsed: boolean; children: ReactNode }) {
  return (
    <MeProvider me={me}>
      <Frame initialCollapsed={sidebarCollapsed}>{children}</Frame>
    </MeProvider>
  );
}

function Frame({ initialCollapsed, children }: { initialCollapsed: boolean; children: ReactNode }) {
  // Role, navigation and areas follow the server's account; live data (Sparks) the fresh /me.
  const shell = useShellMe();
  const live = useMe();
  const role = shell.user.role;
  const home = roleHome(role);
  const items = navFor(role);
  const unverified = role === "brand" && !live.user.email_verified_at && Boolean(live.user.email);
  const [collapsed, setCollapsed] = useState(initialCollapsed);

  const stats = useAdminStats(role === "admin").data;
  const queues: QueueCounts = stats
    ? { reports: stats.reports.open, disputes: stats.deals.disputed, verification: stats.brands.unverified }
    : null;

  const toggle = useCallback(() => {
    setCollapsed((prev) => {
      const next = !prev;
      try {
        document.cookie = `${SIDEBAR_COOKIE}=${next ? "collapsed" : "expanded"}; Path=/; Max-Age=${ONE_YEAR}; SameSite=Lax`;
      } catch {
        // Cookies blocked: the choice still holds for this visit.
      }
      return next;
    });
  }, []);

  return (
    <div
      className="min-h-dvh [--gap:0.75rem] xl:[--gap:1rem]"
      style={{ "--sidebar-w": collapsed ? "5rem" : "15rem" } as CSSProperties}
    >
      <Sidebar items={items} home={home} collapsed={collapsed} queues={queues} />

      <div className="px-[var(--gap)] transition-[padding-left] duration-300 ease-[cubic-bezier(0.16,1,0.3,1)] motion-reduce:transition-none lg:pl-[calc(var(--sidebar-w)+var(--gap)*2)]">
        <TopBar
          me={live}
          items={items}
          home={home}
          sparks={role === "brand" ? live.wallet.sparks : null}
          collapsed={collapsed}
          onToggle={toggle}
        />

        {unverified && <VerifyBanner email={live.user.email ?? ""} />}

        <main
          id="main"
          tabIndex={-1}
          className="pb-[calc(6.5rem+env(safe-area-inset-bottom))] pt-4 outline-none lg:pb-12 lg:pt-5"
        >
          {children}
        </main>
      </div>

      <BottomNav items={items} queues={queues} />
    </div>
  );
}
