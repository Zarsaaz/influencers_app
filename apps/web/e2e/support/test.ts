import { test as base, type BrowserContext } from "@playwright/test";

export { expect } from "@playwright/test";

/** A 1×1 transparent PNG. */
const PIXEL = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=",
  "base64",
);

/** Mock Instagram media come from picsum.photos (live media from Instagram's CDNs). */
function isThirdPartyImage(url: URL): boolean {
  return /(^|\.)picsum\.photos$|\.cdninstagram\.com$|\.fbcdn\.net$/.test(url.hostname);
}

/**
 * Serves third-party images from memory. A creator profile loads a dozen photos from picsum.photos,
 * which can take long enough to hold up the page's `load` event; the suite tests CollabSeal, not
 * someone else's CDN, and should not need the internet.
 */
export async function stubThirdPartyImages(context: BrowserContext): Promise<void> {
  await context.route(isThirdPartyImage, (route) =>
    route.fulfill({ status: 200, contentType: "image/png", body: PIXEL }),
  );
}

/** `test` with the default context (and its `page`) using the image stub. */
export const test = base.extend({
  context: async ({ context }, provide) => {
    await stubThirdPartyImages(context);
    await provide(context);
  },
});
