import { BadgeCheck, Ban, Banknote, Check, CircleCheck, Flag, PackageCheck, PencilLine, Send, Undo2, X, type LucideIcon } from "lucide-react";
import { api, unwrap } from "@/lib/api/client";
import type { Compensation, Deal, DealAction } from "@/lib/api/types";

/** Text fields an action can send (SPEC §4 "Body"): `reason`, `post_url`, `note`, `reference`. */
export type ActionFieldName = "reason" | "post_url" | "note" | "reference";
export type ActionBody = Partial<Record<ActionFieldName, string>>;

export type ActionField = {
  name: ActionFieldName;
  required: boolean;
  max: number;
  /** `textarea` (default) for notes and reasons, `line` for a short reference, `url` for a link. */
  type?: "textarea" | "line" | "url";
  /** Client-side format check before the request; returns a key of `deal.fieldErrors`. */
  validate?: (value: string) => "postUrl" | null;
};

/** What a copy variant may depend on. */
export type VariantDeal = { compensation: Compensation; revision_note?: string | null };

const barter = (deal: VariantDeal) => (deal.compensation === "barter" ? "barter" : null);

export type ActionConfig = {
  /**
   * primary = the main move (volt), neutral = outline, danger = closes the deal for good,
   * quiet = a rare escape hatch (dispute) that should not compete with the next step.
   */
  tone: "primary" | "neutral" | "danger" | "quiet";
  icon: LucideIcon;
  /**
   * A copy variant for this deal, e.g. `"barter"` → `deal.actions["mark-paid.barter"]` and
   * `deal.dialogs["mark-paid.barter"]` (each falls back to the plain action's copy).
   */
  variant?: (deal: VariantDeal) => string | null;
  /** Icons per variant (else `icon`). */
  variantIcons?: Record<string, LucideIcon>;
  /** Ask first in a dialog (copy in `deal.dialogs[action]`), optionally with one text field. */
  confirm?: { field?: ActionField };
  run: (id: string, body: ActionBody) => Promise<Deal>;
  /** Hands the brand's Spark back, so `/me` (the Sparks pill) must refresh. */
  refunds?: boolean;
};

const path = (id: string) => ({ params: { path: { id } } });

const INSTAGRAM_HOSTS = new Set(["instagram.com", "www.instagram.com", "m.instagram.com"]);

/**
 * Loose mirror of the API's `parse_post_url`: an Instagram post or reel permalink, with or without
 * the scheme, `m.` host, a username segment or tracking parameters. The API has the final word.
 */
export function isInstagramPostUrl(raw: string): boolean {
  const value = raw.trim();
  if (!value || /\s/.test(value)) return false;
  let url: URL;
  try {
    url = new URL(value.includes("://") ? value : `https://${value}`);
  } catch {
    return false;
  }
  if (!["https:", "http:"].includes(url.protocol) || !INSTAGRAM_HOSTS.has(url.hostname)) return false;
  const segments = url.pathname.split("/").filter(Boolean);
  const at = segments.slice(0, 2).findIndex((s) => s === "p" || s === "reel" || s === "reels");
  if (at < 0 || segments.length !== at + 2) return false;
  return /^[A-Za-z0-9_-]{5,64}$/.test(segments[at + 1] ?? "");
}

/**
 * Every deal action the web app can perform. The deal room and lists show a button only for actions
 * that are both in the deal's `allowed_actions` and here, so a new action is one entry plus its copy
 * in `deal.actions` / `deal.dialogs` / `deal.done`.
 */
export const DEAL_ACTIONS: Partial<Record<DealAction, ActionConfig>> = {
  accept: {
    tone: "primary",
    icon: Check,
    run: (id) => unwrap(api.POST("/api/v1/deals/{id}/accept", path(id))),
  },
  decline: {
    tone: "neutral",
    icon: X,
    confirm: { field: { name: "reason", required: false, max: 500 } },
    refunds: true,
    run: (id, body) => unwrap(api.POST("/api/v1/deals/{id}/decline", { ...path(id), body: { reason: body.reason || null } })),
  },
  withdraw: {
    tone: "neutral",
    icon: Undo2,
    confirm: {},
    refunds: true,
    run: (id) => unwrap(api.POST("/api/v1/deals/{id}/withdraw", path(id))),
  },
  cancel: {
    tone: "danger",
    icon: Ban,
    confirm: { field: { name: "reason", required: true, max: 500 } },
    run: (id, body) => unwrap(api.POST("/api/v1/deals/{id}/cancel", { ...path(id), body: { reason: body.reason ?? "" } })),
  },
  submit: {
    tone: "primary",
    icon: Send,
    // After "Request changes" the creator sends a new version.
    variant: (deal) => (deal.revision_note ? "revision" : null),
    confirm: {
      field: {
        name: "post_url",
        required: true,
        max: 500,
        type: "url",
        validate: (value) => (isInstagramPostUrl(value) ? null : "postUrl"),
      },
    },
    run: (id, body) => unwrap(api.POST("/api/v1/deals/{id}/submit", { ...path(id), body: { post_url: body.post_url ?? "" } })),
  },
  "request-revision": {
    tone: "neutral",
    icon: PencilLine,
    confirm: { field: { name: "note", required: true, max: 1000 } },
    run: (id, body) =>
      unwrap(api.POST("/api/v1/deals/{id}/request-revision", { ...path(id), body: { note: body.note ?? "" } })),
  },
  approve: {
    tone: "primary",
    icon: BadgeCheck,
    variant: barter,
    confirm: {},
    run: (id) => unwrap(api.POST("/api/v1/deals/{id}/approve", path(id))),
  },
  "mark-paid": {
    tone: "primary",
    icon: Banknote,
    variant: barter,
    variantIcons: { barter: PackageCheck },
    confirm: { field: { name: "reference", required: false, max: 200, type: "line" } },
    run: (id, body) =>
      unwrap(api.POST("/api/v1/deals/{id}/mark-paid", { ...path(id), body: { reference: body.reference || null } })),
  },
  "confirm-payment": {
    tone: "primary",
    icon: CircleCheck,
    variant: barter,
    variantIcons: { barter: PackageCheck },
    confirm: {},
    run: (id) => unwrap(api.POST("/api/v1/deals/{id}/confirm-payment", path(id))),
  },
  dispute: {
    tone: "quiet",
    icon: Flag,
    confirm: { field: { name: "reason", required: true, max: 1000 } },
    run: (id, body) => unwrap(api.POST("/api/v1/deals/{id}/dispute", { ...path(id), body: { reason: body.reason ?? "" } })),
  },
};

/** Copy keys to try for an action on this deal, most specific first (`["mark-paid.barter", "mark-paid"]`). */
export function actionCopyKeys(action: DealAction, deal?: VariantDeal): string[] {
  const variant = deal ? DEAL_ACTIONS[action]?.variant?.(deal) : null;
  return variant ? [`${action}.${variant}`, action] : [action];
}

/** The first copy entry that exists for an action on this deal. */
export function pickCopy<T>(table: Record<string, T>, action: DealAction, deal?: VariantDeal): T | undefined {
  for (const key of actionCopyKeys(action, deal)) if (table[key] !== undefined) return table[key];
  return undefined;
}

/** The icon of an action on this deal (variants may have their own). */
export function actionIcon(action: DealAction, deal?: VariantDeal): LucideIcon | undefined {
  const config = DEAL_ACTIONS[action];
  const variant = deal ? config?.variant?.(deal) : null;
  return (variant && config?.variantIcons?.[variant]) || config?.icon;
}

const TONE_ORDER = { primary: 0, neutral: 1, danger: 2, quiet: 3 } as const;

/** The deal's allowed actions this app knows how to perform, primary first and quiet last. */
export function availableActions(deal: Pick<Deal, "allowed_actions">): DealAction[] {
  return deal.allowed_actions
    .filter((a) => DEAL_ACTIONS[a])
    .sort((a, b) => TONE_ORDER[DEAL_ACTIONS[a]?.tone ?? "neutral"] - TONE_ORDER[DEAL_ACTIONS[b]?.tone ?? "neutral"]);
}
