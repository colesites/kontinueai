import { expect, test } from "bun:test";
import { installersIn } from "./desktop-release";

const names = (files: string[]) =>
	Object.fromEntries(
		Object.entries(installersIn(files.map((name) => ({ name })))).map(
			([platform, file]) => [platform, file?.name],
		),
	);

test("each Mac chip has its own file", () => {
	const found = names([
		"Kontinue.AI_0.3.0-alpha.1_aarch64.dmg",
		"Kontinue.AI_0.3.0-alpha.1_x64.dmg",
		"Kontinue.AI_0.3.0-alpha.1_x64-setup.exe",
		"Kontinue.AI_0.3.0-alpha.1_x64-setup.exe.sig",
	]);
	expect(found.mac).toEndWith("_aarch64.dmg");
	expect(found["mac-intel"]).toEndWith("_x64.dmg");
	expect(found.windows).toEndWith("-setup.exe");
});

test("a release up to 0.2 has one file for both", () => {
	const found = names(["Kontinue.AI_0.2.0-alpha.2_universal.dmg"]);
	expect(found.mac).toEndWith("_universal.dmg");
	expect(found["mac-intel"]).toEndWith("_universal.dmg");
});
