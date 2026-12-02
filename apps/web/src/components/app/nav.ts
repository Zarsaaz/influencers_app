import {
  BadgeCheck,
  Compass,
  Flag,
  Gauge,
  Handshake,
  Inbox,
  LayoutDashboard,
  Megaphone,
  Receipt,
  ScrollText,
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
};

/** Role-aware navigation (SPEC §12). */
export const NAV: Record<"brand" | "creator" | "admin", NavItem[]> = {
  brand: [
    { href: "/brand", label: "dashboard", icon: LayoutDashboard, exact: true },
    { href: "/brand/discover", label: "discover", icon: Compass, also: ["/brand/creators"] },
    { href: "/brand/deals", label: "deals", icon: Handshake, also: ["/brand/offers"] },
    { href: "/brand/campaigns", label: "campaigns", icon: Megaphone },
    { href: "/brand/billing", label: "billing", icon: Wallet },
  ],
  creator: [
    { href: "/creator", label: "dashboard", icon: LayoutDashboard, exact: true },
    { href: "/creator/offers", label: "offers", icon: Inbox, also: ["/creator/deals", "/creator/brands"] },
    { href: "/creator/campaigns", label: "campaigns", icon: Megaphone },
    { href: "/creator/profile", label: "profile", icon: UserRound },
    { href: "/creator/billing", label: "billing", icon: Wallet },
  ],
  admin: [
    { href: "/admin", label: "overview", icon: Gauge, exact: true },
    { href: "/admin/users", label: "users", icon: Users },
    { href: "/admin/brands", label: "brands", icon: BadgeCheck },
    { href: "/admin/reports", label: "reports", icon: Flag },
    { href: "/admin/orders", label: "orders", icon: Receipt },
    { href: "/admin/deals", label: "deals", icon: Handshake },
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
