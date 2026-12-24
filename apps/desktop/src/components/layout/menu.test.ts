// The menu bar is built in Rust and answered in MenuBridge: every item must
// point at something that exists here.

import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { KEYBINDING_COMMANDS } from "@/lib/kode-keybindings";

const read = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");
const menu = read("../../../src-tauri/src/menu.rs").split("#[cfg(test)]")[0] ?? "";
const bridge = read("./MenuBridge.tsx");
const all = (text: string, pattern: RegExp) => [...text.matchAll(pattern)].map((match) => match[1] ?? "");

test("menu shortcuts run commands that exist, with the same default keys", () => {
  const commands = new Map(KEYBINDING_COMMANDS.map((command) => [command.id, command]));
  const items = [...menu.matchAll(/cmd\("([^"]+)", "[^"]+", (None|Some\("([^"]+)"\))/g)];
  expect(items.length).toBeGreaterThan(20);
  for (const [, id = "", , keys] of items) {
    expect(commands.has(id), id).toBe(true);
    if (keys) expect(commands.get(id)?.defaultKeys, id).toBe(keys.replaceAll("\\\\", "\\"));
  }
});

test("every other item is answered", () => {
  const native = ["zoom-in", "zoom-out", "zoom-reset", "close-window", "fullscreen"];
  for (const id of all(menu, /[^_]action\(app, "([^"]+)"/g)) if (!native.includes(id)) expect(bridge.includes(`"app:${id}"`), id).toBe(true);
});

test("the Go menu has the rail's screens, in its order", () => {
  const rail = [...read("./AppRail.tsx").matchAll(/\{ tab: "([^"]+)", label: "([^"]+)"/g)].map(([, tab, label]) => `${tab} ${label}`);
  const screens = menu.slice(menu.indexOf("const SCREENS"), menu.indexOf("const ZOOM_STEPS"));
  expect([...screens.matchAll(/\("([^"]+)", "([^"]+)"\)/g)].map(([, tab, label]) => `${tab} ${label}`)).toEqual(rail);
});
