import {
  BadgeCheck,
  Bell,
  Compass,
  Flag,
  Gauge,
  Gavel,
  Handshake,
  Inbox,
  LayoutDashboard,
  Megaphone,
  Receipt,
  ScrollText,
  Settings,
  Sparkles,
  Store,
  UserRound,
  Users,
  Wallet,
  type LucideIcon,
} from "lucide-react";
import type { AppCopy } from "@/i18n/app";

export type NavItem = {
  href: string;
  label: keyof AppCopy["appNav"];
  icon: LucideIcon;
  /** Only active on an exact match (dashboards, so /brand doesn't light up on /brand/deals). */
  exact?: boolean;
  /** Other sections that belong to this item (a creator profile opened from Discover). */
  also?: string[];
  /** Kept in the phone tab bar; the others move into its "More" menu (admins have eight areas). */
  phone?: boolean;
  /** An admin work queue: the sidebar shows how many items wait in it. */
  queue?: AdminQueue;
};

export type AdminQueue = "reports" | "disputes" | "verification";

/** Role-aware navigation (SPEC §12). */
export const NAV: Record<"brand" | "creator" | "admin", NavItem[]> = {
  brand: [
    { href: "/brand", label: "dashboard", icon: LayoutDashboard, exact: true, phone: true },
    { href: "/brand/discover", label: "discover", icon: Compass, also: ["/brand/creators"], phone: true },
    { href: "/brand/deals", label: "deals", icon: Handshake, also: ["/brand/offers"], phone: true },
    { href: "/brand/campaigns", label: "campaigns", icon: Megaphone, phone: true },
    { href: "/brand/billing", label: "billing", icon: Wallet, phone: true },
  ],
  creator: [
    { href: "/creator", label: "dashboard", icon: LayoutDashboard, exact: true, phone: true },
    { href: "/creator/offers", label: "offers", icon: Inbox, also: ["/creator/deals", "/creator/brands"], phone: true },
    { href: "/creator/campaigns", label: "campaigns", icon: Megaphone, phone: true },
    { href: "/creator/profile", label: "profile", icon: UserRound, phone: true },
    { href: "/creator/billing", label: "billing", icon: Wallet, phone: true },
  ],
  // What admins actually do, in order: watch, find people, then the three queues, then the records.
  admin: [
    { href: "/admin", label: "overview", icon: Gauge, exact: true, phone: true },
    { href: "/admin/users", label: "users", icon: Users, phone: true },
    { href: "/admin/verification", label: "verification", icon: BadgeCheck, queue: "verification" },
    { href: "/admin/reports", label: "reports", icon: Flag, queue: "reports", phone: true },
    { href: "/admin/disputes", label: "disputes", icon: Gavel, queue: "disputes", phone: true },
    { href: "/admin/deals", label: "deals", icon: Handshake },
    { href: "/admin/orders", label: "orders", icon: Receipt },
    { href: "/admin/audit", label: "audit", icon: ScrollText },
  ],
};

export function navFor(role: string): NavItem[] {
  return role === "brand" || role === "admin" ? NAV[role] : NAV.creator;
}

function within(pathname: string, href: string): boolean {
  return pathname === href || pathname.startsWith(`${href}/`);
}

export function isActive(item: NavItem, pathname: string): boolean {
  if (item.exact) return pathname === item.href;
  return within(pathname, item.href) || (item.also ?? []).some((href) => within(pathname, href));
}

/* ------------------------------------------------------------------ top bar trail */

export type CrumbKey = keyof AppCopy["shell"]["crumbs"];

/** Pages outside the sidebar: their own icon and name in the top bar. */
const STANDALONE: { href: string; icon: LucideIcon; label: CrumbKey }[] = [
  { href: "/settings", icon: Settings, label: "settings" },
  { href: "/notifications", icon: Bell, label: "notifications" },
  { href: "/brand/profile", icon: Store, label: "brandProfile" },
  { href: "/creator/onboarding", icon: Sparkles, label: "onboarding" },
];

/**
 * Sub-pages under a section, as crumbs after the section's name. `parent` adds a middle crumb that
 * links one level up (a campaign's offer page links back to the campaign).
 */
const SUBPAGES: { re: RegExp; label: CrumbKey; parent?: { label: CrumbKey; depth: number } }[] = [
  { re: /^\/brand\/creators\/[^/]+$/, label: "creator" },
  { re: /^\/brand\/offers\/new$/, label: "newOffer" },
  { re: /^\/brand\/deals\/[^/]+$/, label: "dealRoom" },
  { re: /^\/brand\/campaigns\/new$/, label: "newCampaign" },
  { re: /^\/brand\/campaigns\/[^/]+$/, label: "campaign" },
  { re: /^\/brand\/campaigns\/[^/]+\/offer$/, label: "newOffer", parent: { label: "campaign", depth: 3 } },
  { re: /^\/creator\/deals\/[^/]+$/, label: "dealRoom" },
  { re: /^\/creator\/brands\/[^/]+$/, label: "brand" },
  { re: /^\/creator\/campaigns\/[^/]+$/, label: "campaign" },
  { re: /^\/admin\/users\/[^/]+$/, label: "user" },
  { re: /^\/admin\/deals\/[^/]+$/, label: "deal" },
];

export type Crumb = { label: string; href?: string };

/**
 * Where the viewer is, for the top bar: the section's icon, then its name and any sub-page
 * ("Deals › Deal room"). Every crumb but the last links back up.
 */
export function trailFor(
  pathname: string,
  items: NavItem[],
  t: Pick<AppCopy, "appNav"> & { shell: Pick<AppCopy["shell"], "crumbs"> },
): { icon: LucideIcon; crumbs: Crumb[] } | null {
  const standalone = STANDALONE.find((s) => within(pathname, s.href));
  if (standalone) return { icon: standalone.icon, crumbs: [{ label: t.shell.crumbs[standalone.label] }] };

  const item = items.find((i) => isActive(i, pathname));
  if (!item) return null;
  const section: Crumb = { label: t.appNav[item.label] };
  const sub = SUBPAGES.find((s) => s.re.test(pathname));
  if (!sub) return { icon: item.icon, crumbs: [section] };

  const crumbs: Crumb[] = [{ ...section, href: item.href }];
  if (sub.parent) {
    const href = pathname.split("/").slice(0, sub.parent.depth + 1).join("/");
    crumbs.push({ label: t.shell.crumbs[sub.parent.label], href });
  }
  crumbs.push({ label: t.shell.crumbs[sub.label] });
  return { icon: item.icon, crumbs };
}
