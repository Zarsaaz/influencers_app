import type { AppCopy } from "@/i18n/app";
import { fmt } from "@/i18n/format";
import type { Notification, Role } from "@/lib/api/types";
import { formatPkr } from "@/lib/money";
import { formatDay } from "@/lib/numbers";
import type { Lang } from "@/lib/site";
import { PLATFORM_MESSAGE, type PlatformMessageKind } from "./constants";

/** Every `{placeholder}` in `template` has a non-empty value. */
function filled(template: string, vars: Record<string, string>): boolean {
  for (const [, key] of template.matchAll(/\{(\w+)\}/g)) if (!key || !vars[key]) return false;
  return true;
}

/**
 * A notification's heading and body in the reader's language. English keeps the API's own text
 * (names and amounts already in it). Roman Urdu renders from `kind` + `params` when the template's
 * values are all there (a kind without params uses a template without placeholders); otherwise the
 * heading falls back to our label for the kind and the body to the API's English.
 */
export function notificationText(
  n: Notification,
  lang: Lang,
  role: Role,
  t: Pick<AppCopy, "notif" | "deal" | "billing">,
): { title: string; body: string } {
  // The platform team's own subject and words, in whatever language they wrote them; the label from
  // `platformMessage` says (in the reader's language) who sent it and how serious it is.
  if (n.kind === PLATFORM_MESSAGE) return { title: n.title || (t.notif.kinds[n.kind] ?? ""), body: n.body };
  if (lang === "en") return { title: n.title, body: n.body };
  const fallback = { title: t.notif.kinds[n.kind] ?? n.title, body: n.body };
  // Kinds without params (brand_verified) still render when their template has no placeholders.
  const p: NonNullable<Notification["params"]> = n.params ?? {};

  const barter = p.compensation === "barter";
  const keys = [
    barter ? `${n.kind}.${role}.barter` : null,
    `${n.kind}.${role}`,
    barter ? `${n.kind}.barter` : null,
    n.kind,
  ].filter((k): k is string => k !== null);
  const template = keys.map((k) => t.notif.text[k]).find(Boolean);
  if (!template) return fallback;

  const amount = typeof p.amount_paisa === "number" ? formatPkr(p.amount_paisa) : "";
  const pay = barter
    ? t.deal.product
    : p.compensation === "paid_plus_product" && amount
      ? `${amount} ${t.deal.plusProduct}`
      : amount;
  const vars: Record<string, string> = {
    name: p.other_party ?? "",
    title: p.deal_title ?? "",
    amount,
    pay,
    date: p.date ? formatDay(p.date, true) : "",
    days: typeof p.days_late === "number" ? String(p.days_late) : "",
    rating: typeof p.rating === "number" ? String(p.rating) : "",
    text: p.text ?? "",
    reference: p.reference ?? "",
    pass: p.product ? (t.billing.passNames[p.product] ?? p.product) : "",
    campaign: p.campaign_title ?? "",
  };
  if (!filled(template.title, vars) || !filled(template.body, vars)) return fallback;

  let body = fmt(template.body, vars);
  if (template.suffix && vars.text) body += fmt(template.suffix, vars);
  if (n.kind === "payment_marked" && vars.reference && t.notif.referenceSuffix) body += fmt(t.notif.referenceSuffix, vars);
  return { title: fmt(template.title, vars), body };
}

/**
 * For a message from the platform team (`platform_message`): how serious it is (`info`, `warning` or
 * `final_warning`, info when the API sent nothing we know) and its label in the reader's language.
 * Null for every other kind.
 */
export function platformMessage(
  n: Notification,
  t: Pick<AppCopy, "notif">,
): { kind: PlatformMessageKind; label: string } | null {
  if (n.kind !== PLATFORM_MESSAGE) return null;
  const raw = n.params?.message_kind;
  const kind: PlatformMessageKind = raw === "warning" || raw === "final_warning" ? raw : "info";
  return { kind, label: t.notif.platform[kind] ?? kind };
}
