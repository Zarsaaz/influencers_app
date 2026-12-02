"use client";

import { Clock } from "lucide-react";
import Link from "next/link";
import { createContext, useContext, type ReactNode } from "react";
import { usePrefs } from "@/components/providers";
import { cn } from "@/lib/cn";

/**
 * Whether Sparks and passes can be bought right now (`GET /billing/summary` `purchases_enabled`; false
 * while the API runs with `PAYMENT_PROVIDER=off`). The app layout reads it once on the server.
 */
const PurchasesContext = createContext(true);

export function PurchasesProvider({ enabled, children }: { enabled: boolean; children: ReactNode }) {
  return <PurchasesContext.Provider value={enabled}>{children}</PurchasesContext.Provider>;
}

export function usePurchasesEnabled(): boolean {
  return useContext(PurchasesContext);
}

/**
 * A buy or upsell button. While purchases are closed it turns into a quiet "Purchases open soon" chip
 * (not a link: there is nothing to buy yet), so the benefit around it still reads but nobody lands on
 * a dead end. `soonClassName` sets the chip's colours for the surface it sits on.
 */
export function PurchaseLink({
  href,
  className,
  soonClassName,
  newTab = false,
  children,
}: {
  href: string;
  className: string;
  soonClassName?: string;
  /** Open billing in a new tab (keeps a draft on the page). */
  newTab?: boolean;
  children: ReactNode;
}) {
  const enabled = usePurchasesEnabled();
  const t = usePrefs().t.billing.soon;
  if (!enabled) return <SoonChip className={soonClassName} label={t.chip} />;
  if (newTab) {
    return (
      <a href={href} target="_blank" rel="noopener" className={className}>
        {children}
      </a>
    );
  }
  return (
    <Link href={href} className={className}>
      {children}
    </Link>
  );
}

/** "Purchases open soon": a status, not a control. Ink on bright fills by default. */
export function SoonChip({ label, className }: { label: string; className?: string }) {
  return (
    <span
      className={cn(
        "inline-flex min-h-10 shrink-0 items-center gap-2 rounded-full border-2 border-dashed border-current px-4 text-sm font-semibold",
        className,
      )}
    >
      <Clock className="size-4 shrink-0" aria-hidden /> {label}
    </span>
  );
}
