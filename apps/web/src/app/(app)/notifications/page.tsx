import type { Metadata } from "next";
import { NOTIFICATIONS_PER_PAGE } from "@/features/notifications/constants";
import { NotificationsView } from "@/features/notifications/notifications-view";
import { fetchNotificationsPage } from "@/lib/api/server";

export const metadata: Metadata = { title: "Notifications" };

/** Notifications inbox (SPEC §12), first page rendered on the server. */
export default async function NotificationsPage() {
  const initialPage = await fetchNotificationsPage(NOTIFICATIONS_PER_PAGE);
  return <NotificationsView initialPage={initialPage} />;
}
