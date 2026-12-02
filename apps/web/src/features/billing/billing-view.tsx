"use client";

import { RefreshCw } from "lucide-react";
import { useRef, useState } from "react";
import { useMe } from "@/components/app/me-context";
import { PageHeader } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import type { BillingSummary, Order, PaymentMethod } from "@/lib/api/types";
import { passKindFor, useBillingSummary, type BillingRole } from "./api";
import { BuyPanel } from "./buy-panel";
import { ComingSoonPanel } from "./coming-soon";
import { History } from "./history";
import { OrderReturn } from "./order-return";
import { usePurchasesEnabled } from "./purchases";
import { PassPanel, SparksBox } from "./wallet";

/**
 * /brand/billing and /creator/billing (SPEC §6, §7, §12): the payment outcome when coming back from
 * checkout (`?order=`), balance and pass, buying (`?product=` preselects), and history. While
 * purchases are closed (`purchases_enabled: false`) a "coming soon" panel takes the buy panel's place.
 * Phones: outcome, Sparks (brands), buy, pass, history.
 */
export function BillingView({
  role,
  initialSummary,
  initialProduct,
  initialOrderId,
}: {
  role: BillingRole;
  initialSummary: BillingSummary | null;
  initialProduct: string | null;
  initialOrderId: string | null;
}) {
  const me = useMe();
  const { t: all } = usePrefs();
  const t = all.billing;
  const summary = useBillingSummary(initialSummary);
  const layoutSaysOpen = usePurchasesEnabled();
  const purchasesEnabled = summary.data?.purchases_enabled ?? layoutSaysOpen;
  // Kept in state: the URL loses `?order=` once the outcome is known, the panel stays until dismissed.
  const [orderId, setOrderId] = useState(initialOrderId);
  const [productId, setProductId] = useState(initialProduct);
  const [method, setMethod] = useState<PaymentMethod>("jazzcash");
  const payRef = useRef<HTMLButtonElement>(null);
  const buyRef = useRef<HTMLDivElement>(null);

  const products = summary.data?.products ?? [];
  const passes = summary.data?.passes ?? me.passes;
  const sparks = summary.data?.sparks ?? me.wallet.sparks;
  const selectedId = products.some((p) => p.id === productId) ? productId : (products[0]?.id ?? null);
  const passKind = passKindFor(role);

  /** Jump to the buy panel with a product picked, and put focus on Pay. */
  function focusBuy(product: string | null, nextMethod?: PaymentMethod) {
    if (product) setProductId(product);
    if (nextMethod) setMethod(nextMethod);
    requestAnimationFrame(() => {
      const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
      buyRef.current?.scrollIntoView({ behavior: reduce ? "auto" : "smooth", block: "start" });
      payRef.current?.focus({ preventScroll: true });
    });
  }

  function retry(order: Order) {
    setOrderId(null);
    focusBuy(order.product, order.method);
  }

  return (
    <>
      <PageHeader title={t.title} sub={role === "brand" ? t.subBrand : t.subCreator} />

      {orderId && (
        <OrderReturn
          id={orderId}
          role={role}
          products={products}
          sparks={summary.data?.sparks}
          passes={passes}
          onDismiss={() => setOrderId(null)}
          onRetry={retry}
        />
      )}

      <div className="flex flex-col gap-6 xl:grid xl:grid-cols-[minmax(0,1fr)_22rem] xl:items-start">
        <div ref={buyRef} className="order-2 scroll-mt-24 xl:order-none">
          {summary.isPending ? (
            <BuySkeleton />
          ) : !purchasesEnabled ? (
            <ComingSoonPanel role={role} products={products} />
          ) : summary.isError && products.length === 0 ? (
            <Alert
              title={t.productsError}
              action={
                <button type="button" onClick={() => summary.refetch()} className={buttonClasses("outline", "sm")}>
                  <RefreshCw className="size-4" aria-hidden /> {all.common.retry}
                </button>
              }
            />
          ) : (
            <BuyPanel
              role={role}
              products={products}
              passes={passes}
              selectedId={selectedId}
              method={method}
              onProduct={setProductId}
              onMethod={setMethod}
              payRef={payRef}
            />
          )}
        </div>

        <div className="contents xl:flex xl:flex-col xl:gap-6">
          {role === "brand" && <SparksBox sparks={sparks} className="order-1 xl:order-none" />}
          <PassPanel
            kind={passKind}
            passes={passes}
            purchasesEnabled={purchasesEnabled}
            onChoose={() => focusBuy(products.find((p) => p.id === passKind)?.id ?? null)}
            className={role === "brand" ? "order-3 xl:order-none" : "order-1 xl:order-none"}
          />
        </div>
      </div>

      <History role={role} products={products} className="mt-6" />
    </>
  );
}

function BuySkeleton() {
  return (
    <div className="box rounded-3xl p-5 md:p-6" aria-hidden>
      <div className="h-5 w-40 rounded-full bg-surface-2 motion-safe:animate-pulse" />
      <div className="mt-5 space-y-3">
        {[0, 1, 2].map((i) => (
          <div key={i} className="h-[76px] rounded-2xl border-2 border-line motion-safe:animate-pulse" />
        ))}
      </div>
      <div className="mt-6 grid grid-cols-3 gap-3">
        {[0, 1, 2].map((i) => (
          <div key={i} className="h-[72px] rounded-2xl border-2 border-line motion-safe:animate-pulse" />
        ))}
      </div>
    </div>
  );
}
