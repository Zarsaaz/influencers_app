import { expect, type APIRequestContext } from "@playwright/test";
import { MAILPIT_URL } from "./env";

type Address = { Address: string; Name?: string };
type MessageSummary = { ID: string; Subject: string; Created: string; To: Address[] | null };
export type MailpitMessage = { ID: string; Subject: string; Text: string; HTML: string; To: Address[] | null };

/**
 * The newest message to `address` (optionally with a matching subject), waiting for it to arrive.
 * Uses Mailpit's search API, which lists the newest messages first.
 */
export async function newestMessageTo(
  request: APIRequestContext,
  address: string,
  { subject, timeout = 30_000 }: { subject?: RegExp; timeout?: number } = {},
): Promise<MailpitMessage> {
  let id: string | undefined;
  await expect
    .poll(
      async () => {
        const response = await request.get(`${MAILPIT_URL}/api/v1/search`, {
          params: { query: `to:"${address}"`, limit: 20 },
        });
        if (!response.ok()) return undefined;
        const body = (await response.json()) as { messages?: MessageSummary[] };
        id = body.messages?.find((m) => !subject || subject.test(m.Subject))?.ID;
        return id;
      },
      { message: `an email to ${address} in Mailpit (${MAILPIT_URL})`, timeout, intervals: [500, 1_000, 2_000] },
    )
    .toBeTruthy();

  const response = await request.get(`${MAILPIT_URL}/api/v1/message/${id}`);
  expect(response.ok(), `Mailpit message ${id}`).toBe(true);
  return (await response.json()) as MailpitMessage;
}

/**
 * The app link in an email, as a path on the website under test (`/verify-email?token=…`). The API
 * builds absolute links from its own `APP_BASE_URL`; only the path and token matter here.
 */
export function appLinkFrom(message: MailpitMessage, path: "/verify-email" | "/reset-password"): string {
  const pattern = new RegExp(`${path.replace("/", "\\/")}\\?token=([A-Za-z0-9_-]+)`);
  const match = message.Text.match(pattern) ?? message.HTML.match(pattern);
  expect(match, `a ${path} link in "${message.Subject}"`).not.toBeNull();
  return `${path}?token=${match?.[1] ?? ""}`;
}
