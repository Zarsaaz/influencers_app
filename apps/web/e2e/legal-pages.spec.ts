import { expect, test } from "./support/test";

/**
 * The public legal pages Meta App Review and JazzCash ask for: each renders server-side with its
 * heading, the last-updated date, the support address and links to the other two (also from the
 * footer), and switches to Roman Urdu in place.
 */
const PAGES = [
  { path: "/privacy", title: "Privacy policy", heading: "Your data, plainly.", urdu: "Aap ka data, saaf saaf." },
  { path: "/terms", title: "Terms of service", heading: "The rules, simply.", urdu: "Rules, seedhe saade." },
  { path: "/data-deletion", title: "Data deletion", heading: "Delete your data.", urdu: "Apna data delete karo." },
] as const;

test("privacy, terms and data deletion pages render in both languages", async ({ page }) => {
  for (const legal of PAGES) {
    const response = await page.goto(legal.path);
    expect(response?.status(), legal.path).toBe(200);
    await expect(page).toHaveTitle(`${legal.title} · CollabSeal`);
    await expect(page.getByRole("heading", { level: 1, name: legal.heading })).toBeVisible();
    await expect(page.getByText("Last updated:")).toBeVisible();
    await expect(page.getByRole("link", { name: /^support@/ }).first()).toBeVisible();

    const docs = page.getByRole("navigation", { name: "Legal pages" });
    await expect(docs.getByRole("link", { name: "Privacy" })).toHaveAttribute("href", "/privacy");
    await expect(docs.getByRole("link", { name: "Terms" })).toHaveAttribute("href", "/terms");
    await expect(docs.getByRole("link", { name: "Data deletion" })).toHaveAttribute("href", "/data-deletion");
    const footer = page.getByRole("navigation", { name: "Footer" });
    await expect(footer.getByRole("link", { name: "Privacy" })).toHaveAttribute("href", "/privacy");
    await expect(footer.getByRole("link", { name: "Data deletion" })).toHaveAttribute("href", "/data-deletion");
  }

  // The language switch flips the document in place.
  await page.getByRole("radiogroup", { name: "Language" }).getByRole("radio", { name: "UR" }).click();
  await expect(page.getByRole("heading", { level: 1, name: PAGES[2].urdu })).toBeVisible();
  await expect(page.getByText("Aakhri update:")).toBeVisible();
  await page.goto("/privacy");
  await expect(page.getByRole("heading", { level: 1, name: PAGES[0].urdu })).toBeVisible();
});
