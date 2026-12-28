// Adds a real X post or reply to the testimonials on the homepage and /customers.
//
//   bun run add-post https://x.com/name/status/123
//   bun run add-post https://x.com/name/status/123 --avatar ~/Downloads/name.jpg
//
// The text, name, handle and date come from X's own embed service, so a quote
// can't be mistyped or made up. That service has no profile photo: pass one with
// --avatar, or the site shows the person's initial.

import { copyFile, mkdir, readFile, writeFile } from "node:fs/promises";
import { extname, join } from "node:path";

const root = join(import.meta.dirname, "..");
const file = join(root, "src/data/x-posts.json");
const args = process.argv.slice(2);
const at = args.indexOf("--avatar");
const avatar = at >= 0 ? args.splice(at, 2)[1] : undefined;
const id = args[0]?.match(
	/^https:\/\/(?:www\.)?(?:x|twitter)\.com\/\w+\/status\/(\d+)/,
)?.[1];

function stop(message) {
	console.error(message);
	process.exit(1);
}

if (!id || (at >= 0 && !avatar))
	stop("Usage: bun run add-post <link to an X post> [--avatar <image file>]");

const source = new URL("https://publish.twitter.com/oembed");
source.search = new URLSearchParams({
	url: args[0].split("?")[0],
	omit_script: "1",
	hide_thread: "1",
});
const response = await fetch(source);
if (!response.ok)
	stop(
		`X returned ${response.status}. The post may be deleted, private or mistyped.`,
	);
const embed = await response.json();

const NAMED = {
	amp: "&",
	lt: "<",
	gt: ">",
	quot: '"',
	apos: "'",
	nbsp: " ",
	mdash: "—",
};
const plain = (html) =>
	html
		.replace(/<br\s*\/?>/g, "\n")
		.replace(/<[^>]+>/g, "")
		.replace(/&(?:#(\d+)|#x([\da-f]+)|(\w+));/gi, (all, dec, hex, name) =>
			dec || hex
				? String.fromCodePoint(dec ? Number(dec) : Number.parseInt(hex, 16))
				: (NAMED[name] ?? all),
		);

const body = embed.html.match(/<p[^>]*>([\s\S]*?)<\/p>/)?.[1];
const date = embed.html.match(/>([^<]+)<\/a><\/blockquote>/)?.[1];
if (!body || !date) stop("X sent something this script doesn't understand.");

const handle = embed.author_url.split("/").pop();
// A reply starts with the people it answers.
const [, mentions, words] = plain(body).match(/^((?:@\w+\s+)*)([\s\S]*)$/);
const post = {
	id,
	url: `https://x.com/${handle}/status/${id}`,
	name: embed.author_name,
	handle,
	text: words
		.replace(/\s*(?:pic\.twitter\.com|https:\/\/t\.co)\/\S+/g, "")
		.trim(),
	date,
	...(mentions && { replyingTo: mentions.trim().split(/\s+/) }),
};

if (avatar) {
	const extension = extname(avatar).toLowerCase();
	if (![".jpg", ".jpeg", ".png", ".webp"].includes(extension))
		stop("The photo must be a JPG, PNG or WebP file.");
	await mkdir(join(root, "public/people"), { recursive: true });
	await copyFile(avatar, join(root, `public/people/${handle}${extension}`));
	post.avatar = `/people/${handle}${extension}`;
}

const posts = JSON.parse(await readFile(file, "utf8"));
const index = posts.findIndex((item) => item.id === id);
if (index >= 0) posts[index] = { ...posts[index], ...post };
else posts.push(post);
await writeFile(file, `${JSON.stringify(posts, null, "\t")}\n`);

console.log(
	`${index >= 0 ? "Updated" : "Added"} @${handle}, ${date}:\n\n${post.text}`,
);
if (/…$/.test(post.text))
	console.log(
		"\nX shortened this one. Paste the rest into src/data/x-posts.json.",
	);
