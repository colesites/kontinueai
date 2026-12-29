// Fails if the app calls a Convex function the live backend doesn't have, as a
// release made before `convex deploy` would.
//
//   node apps/desktop-native/package/check-convex.mjs          # what people use
//   node apps/desktop-native/package/check-convex.mjs --dev    # your development one
//
// Run it before publishing a release. It uses your `convex login`, or a
// CONVEX_DEPLOY_KEY that may view functions.

import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const app = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const backend = path.resolve(app, "../../packages/backend/convex");

/** "kode:getMessages" wherever the app says it and the backend has a file of that name. */
const called = new Set();
for (const folder of ["src", "engine/src"]) {
	for (const file of readdirSync(path.join(app, folder), { recursive: true })) {
		if (!file.endsWith(".rs") || /tests\.rs$|preview/.test(file)) continue;
		// What tests and previews say isn't asked of anyone.
		const text = readFileSync(path.join(app, folder, file), "utf8").split(
			"#[cfg(test)]",
		)[0];
		for (const [, module, name] of text.matchAll(
			/"([A-Za-z0-9_]+(?:\/[A-Za-z0-9_]+)*):([A-Za-z0-9_]+)"/g,
		)) {
			if (existsSync(path.join(backend, "convex", `${module}.ts`)))
				called.add(`${module}:${name}`);
		}
	}
}

const words = ["convex", "function-spec"];
if (!process.argv.includes("--dev") && !process.env.CONVEX_DEPLOY_KEY)
	words.push("--prod");
const out = execFileSync("bunx", words, {
	cwd: backend,
	encoding: "utf8",
	maxBuffer: 1 << 28,
	shell: process.platform === "win32",
	stdio: ["ignore", "pipe", "inherit"],
});
const there = new Set(
	JSON.parse(out.slice(out.indexOf("{")))
		.functions.filter((one) => one.identifier)
		.map((one) => one.identifier.replace(/\.js:/, ":")),
);
const missing = [...called].filter((name) => !there.has(name)).sort();
if (missing.length) {
	console.error(
		`The backend lacks ${missing.length} of the ${called.size} functions the app calls:\n  ${missing.join("\n  ")}\nDeploy it first: cd packages/backend/convex && bunx convex deploy`,
	);
	process.exit(1);
}
console.log(`The backend has all ${called.size} functions the app calls.`);
