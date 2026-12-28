// Draws the site's social image, public/og.png (1200x630), from the same
// screenshots, logos and fonts as the homepage hero.
//
//   bun scripts/make-og.mjs      (uses the Chrome installed on this computer)
//
// After running it, raise the ?v= number in src/lib/metadata.ts so social apps
// fetch the new file.

import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { chromium } from "playwright-core";

const publicDir = join(import.meta.dirname, "../public");
const TYPES = { svg: "image/svg+xml", webp: "image/webp", png: "image/png" };
const asset = async (path) => {
	const data = await readFile(join(publicDir, path));
	return `data:${TYPES[path.split(".").pop()]};base64,${data.toString("base64")}`;
};

const tile = async (path, x, y, size, turn) =>
	`<div class="tile" style="left:${x}px;top:${y}px;width:${size}px;height:${size}px;border-radius:${size * 0.27}px;transform:rotate(${turn}deg)"><img src="${await asset(path)}" alt=""></div>`;

const tiles = await Promise.all([
	tile("claude-ai-icon.svg", 664, 34, 104, -13),
	tile("openai.svg", 806, 74, 78, 9),
	tile("logos/cursor.svg", 556, 500, 58, -8),
]);

// Antigravity's file is one colour; the gradient is the one the hero uses.
tiles.push(
	`<div class="tile color" style="left:1098px;top:446px;width:84px;height:84px;border-radius:23px;transform:rotate(-9deg);--logo:url(${await asset("logos/antigravity.svg")})"><i></i></div>`,
);

const html = `<!doctype html><meta charset="utf-8">
<link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Bricolage+Grotesque:opsz,wght@12..96,200..800&family=Hanken+Grotesk:wght@100..900&display=block">
<style>
*{box-sizing:border-box;margin:0}
body{width:1200px;height:630px;overflow:hidden;position:relative;background:#fafaf6;color:#17140f;font-family:"Hanken Grotesk"}
.logo{position:absolute;left:60px;top:52px;height:36px}
h1{position:absolute;left:60px;top:158px;font:600 77px/.98 "Bricolage Grotesque";letter-spacing:-.045em;white-space:nowrap}
p{position:absolute;left:62px;top:486px;width:450px;font-size:25px;line-height:1.4;color:#625d54}
.window{position:absolute;left:600px;top:158px;width:860px;transform:rotate(-4deg);border-radius:12px;overflow:hidden;border:1px solid #d9d5cb;box-shadow:0 30px 60px -24px #1711143d}
.phone{position:absolute;left:962px;top:52px;width:204px;transform:rotate(6deg);background:#17140f;border-radius:34px;padding:6px;box-shadow:0 30px 60px -20px #17111466}
.phone div{border-radius:28px;overflow:hidden;background:#fff;padding-top:24px}
img{display:block;width:100%}
.tile{position:absolute;display:grid;place-items:center;background:linear-gradient(135deg,#fff,#f1f0eb);border:1px solid #0000001a;box-shadow:0 12px 28px #14102829}
.logo{width:auto;filter:brightness(0)}
.color i{width:54%;aspect-ratio:1;background:linear-gradient(135deg,#3186ff,#8e5cf6,#ea4335,#fbbc04);mask:var(--logo) center/contain no-repeat}
.tile img{width:54%}
</style>
<img class="logo" src="${await asset("kontinueai.svg")}" alt="">
<h1>Your AI session<br>doesn’t have<br>to end here.<br>Continue.</h1>
<p>The agentic development environment for continuing AI work.</p>
<div class="window"><img src="${await asset("product/desktop-agents.webp")}" alt=""></div>
<div class="phone"><div><img src="${await asset("product/phone-threads.webp")}" alt=""></div></div>
${tiles.join("")}`;

const browser = await chromium.launch({ channel: "chrome" });
try {
	const page = await browser.newPage({
		viewport: { width: 1200, height: 630 },
	});
	await page.setContent(html, { waitUntil: "networkidle" });
	await page.evaluate(() => document.fonts.ready);
	await page.screenshot({ path: join(publicDir, "og.png") });
} finally {
	await browser.close();
}
