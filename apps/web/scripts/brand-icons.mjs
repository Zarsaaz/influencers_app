// Renders the raster brand files from src/app/icon.svg (the logomark):
//   src/app/apple-icon.png      180x180, also the logo in every email header
//   src/app/opengraph-image.png 1200x630, the link preview on WhatsApp, Instagram, X...
// Run after changing the mark: `pnpm --filter web brand:icons` (needs Playwright's Chromium).
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { chromium } from "@playwright/test";

const root = fileURLToPath(new URL("..", import.meta.url));
const mark = readFileSync(`${root}src/app/icon.svg`, "utf8");
// Inlined: a page made with setContent may not load file:// fonts.
const font = (path) => `data:font/woff2;base64,${readFileSync(`${root}node_modules/${path}`).toString("base64")}`;

const head = `<meta charset="utf-8"><style>
@font-face{font-family:Display;src:url(${font("@fontsource-variable/bricolage-grotesque/files/bricolage-grotesque-latin-standard-normal.woff2")});font-weight:200 800}
@font-face{font-family:Serif;font-style:italic;src:url(${font("@fontsource/instrument-serif/files/instrument-serif-latin-400-italic.woff2")})}
@font-face{font-family:Sans;src:url(${font("geist/dist/fonts/geist-sans/Geist-Regular.woff2")})}
@font-face{font-family:Sans;font-weight:700;src:url(${font("geist/dist/fonts/geist-sans/Geist-Bold.woff2")})}
*{box-sizing:border-box}html,body{margin:0;background:#0b0a10;color:#f5f0e6}
.mark svg{display:block;width:100%;height:100%}
.display{font-family:Display;font-weight:800;letter-spacing:-0.04em}
.serif{font-family:Serif;font-style:italic;font-weight:400;color:#d4ff3a;letter-spacing:0}
.sticker{position:absolute;font:700 26px/1 Sans;letter-spacing:.04em;color:#0b0a10;padding:16px 24px;border:3px solid #0b0a10;border-radius:999px;box-shadow:6px 6px 0 #f5f0e6}
</style>`;

const appleIcon = `${head}<div style="width:180px;height:180px;display:grid;place-items:center">
<div class="mark" style="width:136px;height:136px">${mark}</div></div>`;

const ogImage = `${head}<div style="position:relative;width:1200px;height:630px;overflow:hidden;padding:80px">
<div style="display:flex;align-items:center;gap:12px">
  <div class="mark" style="width:58px;height:58px">${mark}</div>
  <div style="display:flex;align-items:baseline;font-size:46px;line-height:1"><span class="display">collab</span><span class="serif" style="font-size:48px">seal</span></div>
</div>
<div class="display" style="margin-top:56px;font-size:112px;line-height:.92">Small following,<br><span class="serif" style="font-size:122px">big</span> deals.</div>
<p style="margin:34px 0 0;max-width:660px;font:400 30px/1.4 Sans;color:#aaa3ba">Paid collabs for Pakistan's micro-creators. Verified stats, clear offers, on-time pay.</p>
<div class="mark" style="position:absolute;right:84px;top:84px;width:320px;height:320px">${mark}</div>
<span class="sticker" style="right:250px;bottom:72px;background:#ff5cc8;transform:rotate(-5deg)">PAYS ON TIME</span>
<span class="sticker" style="right:62px;bottom:122px;background:#d4ff3a;transform:rotate(4deg)">REAL FOLLOWERS</span>
</div>`;

const browser = await chromium.launch();
try {
  for (const [file, html, width, height] of [
    ["apple-icon.png", appleIcon, 180, 180],
    ["opengraph-image.png", ogImage, 1200, 630],
  ]) {
    const page = await browser.newPage({ viewport: { width, height } });
    await page.setContent(html, { waitUntil: "load" });
    await page.evaluate(() => document.fonts.ready);
    await page.screenshot({ path: `${root}src/app/${file}`, omitBackground: false });
    await page.close();
    console.log(`wrote src/app/${file}`);
  }
} finally {
  await browser.close();
}
