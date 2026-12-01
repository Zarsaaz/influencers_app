"use client";

import { Ban, CircleCheck, CircleX, Clock, CreditCard, Smartphone, Wallet, type LucideIcon } from "lucide-react";
import { usePrefs } from "@/components/providers";
import type { OrderStatus, PaymentMethod, Product } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import type { Lang } from "@/lib/site";

export const METHODS: { id: PaymentMethod; icon: LucideIcon }[] = [
  { id: "jazzcash", icon: Wallet },
  { id: "easypaisa", icon: Smartphone },
  { id: "card", icon: CreditCard },
];

/** The method's icon (wallets and card), for history rows. */
export function MethodIcon({ method, className }: { method: string; className?: string }) {
  if (method === "easypaisa") return <Smartphone className={className} aria-hidden />;
  if (method === "card") return <CreditCard className={className} aria-hidden />;
  return <Wallet className={className} aria-hidden />;
}

/** The API's own product name in the reader's language. */
export function productLabel(product: Pick<Product, "label_en" | "label_ur">, lang: Lang): string {
  return lang === "ur" ? product.label_ur : product.label_en;
}

/** Name for a product id (orders), falling back to the id when the catalog no longer lists it. */
export function productName(id: string, products: Product[], lang: Lang): string {
  const product = products.find((p) => p.id === id);
  return product ? productLabel(product, lang) : id;
}

const STATUS: Record<OrderStatus, { icon: LucideIcon; className: string }> = {
  // Bright fills always carry ink text; the icon and word carry the meaning, not the colour.
  paid: { icon: CircleCheck, className: "border-ink bg-volt text-ink" },
  pending: { icon: Clock, className: "border-line bg-surface-2 text-fg" },
  failed: { icon: CircleX, className: "border-ink bg-chai text-ink" },
  cancelled: { icon: Ban, className: "border-line bg-transparent text-muted" },
};

export function StatusChip({ status }: { status: OrderStatus }) {
  const t = usePrefs().t.billing;
  const { icon: Icon, className } = STATUS[status] ?? STATUS.pending;
  return (
    <span
      className={cn(
        "inline-flex h-7 items-center gap-1.5 whitespace-nowrap rounded-full border-2 px-2.5 text-xs font-semibold",
        className,
      )}
    >
      <Icon className="size-3.5 shrink-0" aria-hidden /> {t.statuses[status] ?? status}
    </span>
  );
}
