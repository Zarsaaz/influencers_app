import { expect, type APIRequestContext, type Browser, type BrowserContext, type Page } from "@playwright/test";
import { authFile, BASE_URL, type CachedAccount } from "./env";
import { uniqueEmail, uniquePassword, uniqueTag, uniqueUsername } from "./ids";
import { appLinkFrom, newestMessageTo } from "./mailpit";
import { stubThirdPartyImages } from "./test";
import { chooseRadio } from "./ui";

/** A new browser context (own cookies), optionally signed in as a cached demo account. */
export async function newContext(browser: Browser, account?: CachedAccount): Promise<BrowserContext> {
  const context = await browser.newContext({ baseURL: BASE_URL, ...(account ? { storageState: authFile(account) } : {}) });
  await stubThirdPartyImages(context);
  return context;
}

/** Fills and submits the email sign-in form (brands and admins). `next` goes in the query string as is. */
export async function signInViaForm(
  page: Page,
  { email, password }: { email: string; password: string },
  { next }: { next?: string } = {},
): Promise<void> {
  await page.goto(next === undefined ? "/signin" : `/signin?next=${next}`);
  await expect(page.getByRole("heading", { name: "Welcome back." })).toBeVisible();
  await page.getByLabel("Email", { exact: true }).fill(email);
  await page.getByLabel("Password", { exact: true }).fill(password);
  await page.getByRole("button", { name: "Sign in", exact: true }).click();
}

export type NewBrand = { brandName: string; email: string; password: string };

/** Brand signup through the form; ends signed in on the (unverified) brand dashboard. */
export async function signUpBrand(page: Page, tag: string): Promise<NewBrand> {
  const brand: NewBrand = {
    brandName: `E2E ${uniqueTag(tag)}`.slice(0, 60),
    email: uniqueEmail(tag),
    password: uniquePassword(),
  };
  await page.goto("/signup?role=brand");
  await expect(page.getByRole("heading", { name: "Join CollabSeal." })).toBeVisible();
  await expect(page.getByRole("radio", { name: /^Brand/ })).toBeChecked();
  await page.getByLabel("Brand name").fill(brand.brandName);
  await page.getByLabel("Work email").fill(brand.email);
  await page.getByLabel("Password", { exact: true }).fill(brand.password);
  await page.getByRole("button", { name: "Create brand account" }).click();
  await page.waitForURL((url) => url.pathname === "/brand");
  return brand;
}

/** Opens the verification link from the newest "Confirm your email" message in Mailpit. */
export async function verifyEmailFromMailpit(page: Page, request: APIRequestContext, email: string): Promise<void> {
  const message = await newestMessageTo(request, email, { subject: /confirm your email/i });
  await page.goto(appLinkFrom(message, "/verify-email"));
  await expect(page.getByRole("heading", { name: "Email verified." })).toBeVisible();
}

export type NewCreator = { username: string; displayName: string };

/**
 * A brand-new creator: "Continue with Instagram" → the mock Instagram page's custom account form
 * (unique username, followers, Creator account, natural engagement) → onboarding (niche, city, a
 * reel rate). Ends on the creator dashboard.
 */
export async function newCreator(page: Page, tag: string, { followers = 8_500 }: { followers?: number } = {}): Promise<NewCreator> {
  const creator: NewCreator = { username: uniqueUsername(tag), displayName: `E2E Creator ${uniqueTag(tag)}`.slice(0, 60) };

  // The same link the "Continue with Instagram" button points at; the API redirects to the mock page.
  await page.goto("/api/v1/auth/instagram/start?next=/creator");
  await expect(page.getByRole("heading", { name: "Continue with Instagram (mock)" })).toBeVisible();
  // The mock page wraps each control in its <label>; a select's name also carries its chosen option.
  await page.getByRole("textbox", { name: "Username" }).fill(creator.username);
  await page.getByRole("textbox", { name: "Followers" }).fill(String(followers));
  await page.getByRole("combobox", { name: /^Account type/ }).selectOption("MEDIA_CREATOR");
  await page.getByRole("combobox", { name: /^Engagement/ }).selectOption("natural");
  await page.getByRole("button", { name: "Continue", exact: true }).click();

  await page.waitForURL((url) => url.pathname === "/creator/onboarding");
  await expect(page.getByRole("heading", { name: "Let's set up your profile." })).toBeVisible();
  await page.getByLabel("Display name").fill(creator.displayName);
  await chooseRadio(page.getByRole("radiogroup", { name: "Your niche" }).getByRole("radio", { name: "Fashion", exact: true }));
  await page.getByLabel("City", { exact: true }).selectOption({ label: "Lahore" });
  await page.getByLabel("Reel", { exact: true }).fill("15000");
  await page.getByRole("button", { name: "Finish setup" }).click();
  await page.waitForURL((url) => url.pathname === "/creator");
  return creator;
}
