import { Megaphone, OctagonAlert, TriangleAlert, type LucideIcon } from "lucide-react";

/** Notifications paging. No "use client": the server page and the client list share it. */
export const NOTIFICATIONS_PER_PAGE = 20;

/** A message the platform team sends a user (owner console); `params.message_kind` says how serious. */
export const PLATFORM_MESSAGE = "platform_message";

export type PlatformMessageKind = "info" | "warning" | "final_warning";

/**
 * How each kind of platform message looks in the list: its icon and a solid fill (ink text) for the
 * icon and the label chip, plus a light row tint for the two warnings so they stand apart from the
 * everyday notifications. Info is lilac like other notices; a warning is chai; a final warning pink.
 */
export const PLATFORM_MESSAGE_LOOK: Record<PlatformMessageKind, { icon: LucideIcon; fill: string; row: string }> = {
  info: { icon: Megaphone, fill: "bg-lilac", row: "" },
  warning: { icon: TriangleAlert, fill: "bg-chai", row: "bg-chai/10" },
  final_warning: { icon: OctagonAlert, fill: "bg-pink", row: "bg-pink/10" },
};
