"use client";

import { useQueryClient } from "@tanstack/react-query";
import { ArrowRight, CircleCheck, CircleX, Clock, Loader2, RefreshCw, SearchX, X } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useRef, type ReactNode } from "react";
import { meQueryKey } from "@/components/app/me-context";
import { usePrefs } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { RollingNumber } from "@/components/ui/motion";
import { fmt } from "@/i18n/format";
import { fmtNode } from "@/i18n/format-node";
import { ApiError } from "@/lib/api/client";
import type { Order, Pass, Product } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatPkr } from "@/lib/money";
import { formatKarachiDate } from "@/lib/numbers";
import { activePass, billingKeys, isFinal, passKindOf, useOrderStatus, type BillingRole } from "./api";
import { productName } from "./labels";

const EASE = [0.16, 1, 0.3, 1] as const;
const mono = (text: string | number) => <span className="font-mono">{text}</span>;

/** Drops `?order=` (and `?product=`) once the outcome is known, so a reload doesn't replay it. */
function cleanQuery() {
  const url = new URL(window.location.href);
  if (!url.searchParams.has("order") && !url.searchParams.has("product")) return;
  url.searchParams.delete("order");
  url.searchParams.delete("product");
  window.history.replaceState(null, "", `${url.pathname}${url.search}${url.hash}`);
}

/**
 * Back from the payment page with `?order={id}`: polls the order until it is paid or failed. On
 * paid it refreshes the balance, passes, history and the shell's `/me` (the top-bar Sparks pill,
 * the Brand Pass filters), all from the API, never from the redirect itself.
 */
export function OrderReturn({
  id,
  role,
  products,
  sparks,
  passes,
  onDismiss,
  onRetry,
}: {
  id: string;
  role: BillingRole;
  products: Product[];
  sparks: number | undefined;
  passes: Pass[];
  onDismiss: () => void;
  onRetry: (order: Order) => void;
}) {
  const t = usePrefs().t.billing;
  const queryClient = useQueryClient();
  const router = useRouter();
  const status = useOrderStatus(id);
  const order = status.data;
  const final = isFinal(order);
  const notFound = status.error instanceof ApiError && status.error.status === 404;

  useEffect(() => {
    if (final || notFound) cleanQuery();
  }, [final, notFound]);

  // A settled order changes the order list; a paid one also changes Sparks, passes and /me.
  const settled = final ? order?.status : null;
  useEffect(() => {
    if (!settled) return;
    void queryClient.invalidateQueries({ queryKey: billingKeys.all });
    if (settled === "paid") {
      void queryClient.invalidateQueries({ queryKey: meQueryKey });
      router.refresh();
    }
  }, [settled, queryClient, router]);

  let view: { key: string; node: ReactNode };
  if (notFound) {
    view = {
      key: "not-found",
      node: (
        <Shell tone="plain" icon={<SearchX />} title={t.notFoundTitle} focusOnMount onDismiss={onDismiss}>
          <p className="text-sm leading-relaxed text-muted">{t.notFoundBody}</p>
        </Shell>
      ),
    };
  } else if (status.isError) {
    view = {
      key: "error",
      node: (
        <Alert
          title={t.statusError}
          action={
            <button type="button" onClick={() => status.recheck()} className={buttonClasses("outline", "sm")}>
              <RefreshCw className="size-4" aria-hidden /> {t.checkAgain}
            </button>
          }
        />
      ),
    };
  } else if (!order || (order.status === "pending" && !status.timedOut)) {
    view = {
      key: "pending",
      node: (
        <Shell
          tone="plain"
          icon={<Loader2 className="text-accent-text motion-safe:animate-spin" />}
          title={t.pendingTitle}
        >
          <p className="text-sm leading-relaxed text-muted">{t.pendingBody}</p>
          {order && <OrderLine order={order} products={products} />}
        </Shell>
      ),
    };
  } else if (order.status === "pending") {
    view = {
      key: "slow",
      node: (
        <Shell tone="plain" icon={<Clock />} title={t.slowTitle} focusOnMount onDismiss={onDismiss}>
          <p className="max-w-[60ch] text-sm leading-relaxed text-muted">{t.slowBody}</p>
          <OrderLine order={order} products={products} />
          <button
            type="button"
            onClick={() => status.recheck()}
            disabled={status.isFetching}
            className={buttonClasses("outline", "sm", "mt-4")}
          >
            <RefreshCw className={cn("size-4", status.isFetching && "motion-safe:animate-spin")} aria-hidden />
            {t.checkAgain}
          </button>
        </Shell>
      ),
    };
  } else if (order.status === "paid") {
    view = {
      key: "paid",
      node: (
        <Paid order={order} role={role} products={products} sparks={sparks} passes={passes} onDismiss={onDismiss} />
      ),
    };
  } else {
    view = {
      key: "failed",
      node: (
        <Shell
          tone="chai"
          icon={<CircleX />}
          title={order.status === "cancelled" ? t.cancelledTitle : t.failedTitle}
          focusOnMount
          onDismiss={onDismiss}
        >
          <p className="max-w-[60ch] text-sm leading-relaxed">{t.failedBody}</p>
          {order.failure_reason && (
            <p className="mt-1 text-sm leading-relaxed">{fmt(t.reason, { reason: order.failure_reason })}</p>
          )}
          <OrderLine order={order} products={products} onFill />
          <button type="button" onClick={() => onRetry(order)} className={cn(inkButton, "mt-4")}>
            <RefreshCw className="size-4" aria-hidden /> {t.tryAgain}
          </button>
        </Shell>
      ),
    };
  }

  return (
    <div aria-live="polite" className="mb-6">
      <AnimatePresence mode="wait" initial={false}>
        <motion.div
          key={view.key}
          initial={{ opacity: 0, y: 8 }}
          animate={{ opacity: 1, y: 0 }}
          exit={{ opacity: 0, y: -4 }}
          transition={{ duration: 0.3, ease: EASE }}
        >
          {view.node}
        </motion.div>
      </AnimatePresence>
    </div>
  );
}

const inkButton =
  "tap-target relative inline-flex h-10 items-center justify-center gap-2 rounded-full border-2 border-ink bg-ink px-4 font-display text-sm font-bold tracking-tight text-cream transition-transform duration-150 hover:-translate-y-0.5";

function Paid({
  order,
  role,
  products,
  sparks,
  passes,
  onDismiss,
}: {
  order: Order;
  role: BillingRole;
  products: Product[];
  sparks: number | undefined;
  passes: Pass[];
  onDismiss: () => void;
}) {
  const t = usePrefs().t.billing;
  const product = products.find((p) => p.id === order.product);
  const kind = product ? passKindOf(product) : null;
  const pass = kind ? activePass(passes, kind) : undefined;
  const passName = kind ? (t.passNames[kind] ?? kind) : "";
  const next =
    role === "creator"
      ? { href: "/creator/campaigns", label: t.browseCampaigns }
      : kind
        ? { href: "/brand/discover", label: t.openDiscover }
        : { href: "/brand/discover", label: t.findCreators };

  return (
    <Shell tone="volt" icon={<CircleCheck />} title={t.paidTitle} focusOnMount onDismiss={onDismiss}>
      <ul className="space-y-1 text-sm leading-relaxed">
        {kind && (
          <li className="font-semibold">
            {pass
              ? fmt(t.paidPass, { name: passName, date: formatKarachiDate(pass.ends_at) })
              : fmt(t.paidPassPending, { name: passName })}
          </li>
        )}
        {product && product.sparks > 0 && (
          <li className="font-semibold">
            {fmtNode(kind ? t.paidPassSparks : t.paidSparks, { n: mono(`${product.sparks}`) })}
          </li>
        )}
        {kind && <li>{role === "brand" ? t.unlocked : t.creatorUnlocked}</li>}
      </ul>
      {role === "brand" && sparks !== undefined && (
        <p className="mt-3 text-sm font-semibold">
          {fmtNode(t.newBalance, {
            n: <RollingNumber value={sparks} format={(n) => Math.round(n).toLocaleString("en-PK")} className="font-mono" />,
          })}
        </p>
      )}
      <OrderLine order={order} products={products} onFill />
      <Link href={next.href} className={cn(inkButton, "mt-4")}>
        {next.label} <ArrowRight className="size-4" strokeWidth={2.5} aria-hidden />
      </Link>
    </Shell>
  );
}

/** Product, amount, method and day of the order, as one quiet line. */
function OrderLine({ order, products, onFill = false }: { order: Order; products: Product[]; onFill?: boolean }) {
  const { t: all, lang } = usePrefs();
  const t = all.billing;
  return (
    <p className={cn("mt-3 text-xs", onFill ? "text-ink" : "text-muted")}>
      {productName(order.product, products, lang)} · {mono(formatPkr(order.amount_paisa))} ·{" "}
      {t.methods[order.method] ?? order.method} · {formatKarachiDate(order.created_at)}
    </p>
  );
}

const TONES = {
  plain: "box",
  volt: "border-2 border-ink bg-volt text-ink shadow-[4px_4px_0_0_var(--pop-shadow)]",
  chai: "border-2 border-ink bg-chai text-ink shadow-[4px_4px_0_0_var(--pop-shadow)]",
} as const;

function Shell({
  tone,
  icon,
  title,
  focusOnMount = false,
  onDismiss,
  children,
}: {
  tone: keyof typeof TONES;
  icon: ReactNode;
  title: string;
  /** Final states take focus, so keyboard and screen reader users land on the outcome. */
  focusOnMount?: boolean;
  onDismiss?: () => void;
  children: ReactNode;
}) {
  const t = usePrefs().t.billing;
  const headingRef = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    if (focusOnMount) headingRef.current?.focus();
  }, [focusOnMount]);
  return (
    <section className={cn("rounded-3xl p-5 md:p-6", TONES[tone])}>
      <div className="flex items-start gap-3">
        <span className="mt-0.5 shrink-0 [&>svg]:size-6" aria-hidden>
          {icon}
        </span>
        <div className="min-w-0 flex-1">
          <h2
            ref={headingRef}
            tabIndex={-1}
            className="font-display text-xl font-bold leading-tight tracking-tight"
          >
            {title}
          </h2>
          <div className="mt-2">{children}</div>
        </div>
        {onDismiss && (
          <button
            type="button"
            onClick={onDismiss}
            aria-label={t.dismiss}
            className={cn(
              "-mr-2 -mt-2 grid size-10 shrink-0 place-items-center rounded-full transition-colors",
              tone === "plain" ? "hover:bg-surface-2" : "hover:bg-ink/10",
            )}
          >
            <X className="size-5" aria-hidden />
          </button>
        )}
      </div>
    </section>
  );
}
