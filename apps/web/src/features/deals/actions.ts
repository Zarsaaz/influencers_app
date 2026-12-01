import { Ban, Check, Undo2, X, type LucideIcon } from "lucide-react";
import { api, unwrap } from "@/lib/api/client";
import type { Deal, DealAction } from "@/lib/api/types";

/** Text fields an action can send (SPEC §4 "Body"): C5 uses `reason`; C6 adds `post_url`, `note`, `reference`. */
export type ActionFieldName = "reason" | "post_url" | "note" | "reference";
export type ActionBody = Partial<Record<ActionFieldName, string>>;

export type ActionConfig = {
  /** primary = the main move (volt), danger = closes the deal for good, neutral = everything else. */
  tone: "primary" | "neutral" | "danger";
  icon: LucideIcon;
  /** Ask first in a dialog (copy in `deal.dialogs[action]`), optionally with one text field. */
  confirm?: { field?: { name: ActionFieldName; required: boolean; max: number; type?: "text" | "url" } };
  /** Only shown on the brand's or the creator's side (the API's `allowed_actions` decides anyway). */
  run: (id: string, body: ActionBody) => Promise<Deal>;
  /** Hands the brand's Spark back, so `/me` (the Sparks pill) must refresh. */
  refunds?: boolean;
};

const path = (id: string) => ({ params: { path: { id } } });

/**
 * Every deal action the web app can perform. The deal room and lists show a button only for actions
 * that are both in the deal's `allowed_actions` and here, so a new action (C6: submit,
 * request-revision, approve, mark-paid, confirm-payment, dispute) is one entry plus its copy in
 * `deal.actions` / `deal.dialogs` / `deal.done`.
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
};

/** The deal's allowed actions this app knows how to perform, primary first. */
export function availableActions(deal: Pick<Deal, "allowed_actions">): DealAction[] {
  const order = { primary: 0, neutral: 1, danger: 2 } as const;
  return deal.allowed_actions
    .filter((a) => DEAL_ACTIONS[a])
    .sort((a, b) => order[DEAL_ACTIONS[a]?.tone ?? "neutral"] - order[DEAL_ACTIONS[b]?.tone ?? "neutral"]);
}
