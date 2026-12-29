import { afterAll, beforeEach, expect, test } from "bun:test";

const calls: { command: string; args: Record<string, unknown> }[] = [];
let entries: Record<string, string> = {};
let imported = true;
let release: (() => void) | null = null;
let hold = false;

const invoke = async (command: string, args: Record<string, unknown> = {}) => {
  if (command.startsWith("plugin:")) return 0;
  calls.push({ command, args });
  if (command === "device_open") return { entries, imported, settings: {} };
  if (command === "device_import") return { entries: { ...(args.entries as object), ...entries }, imported: true, settings: {} };
  if (hold) await new Promise<void>((resolve) => { release = resolve; });
};

const web = new Map<string, string>();
const original = Object.getOwnPropertyDescriptor(globalThis, "localStorage");
Object.defineProperty(globalThis, "localStorage", {
  configurable: true,
  value: { get length() { return web.size; }, key: (i: number) => [...web.keys()][i] ?? null, getItem: (k: string) => web.get(k) ?? null, setItem: (k: string, v: string) => web.set(k, v), removeItem: (k: string) => web.delete(k) },
});
const page = Object.getOwnPropertyDescriptor(globalThis, "window");
Object.defineProperty(globalThis, "window", { configurable: true, value: { addEventListener() {}, __TAURI_INTERNALS__: { invoke, transformCallback: () => 0 } } });
afterAll(() => {
  if (original) Object.defineProperty(globalThis, "localStorage", original);
  else Reflect.deleteProperty(globalThis, "localStorage");
  if (page) Object.defineProperty(globalThis, "window", page);
  else Reflect.deleteProperty(globalThis, "window");
});

const { deviceStore, openDeviceStore } = await import("./device-store?test" as "./device-store");
const applied = () => calls.filter((call) => call.command === "device_apply").map((call) => call.args.changes);
const settle = () => new Promise((resolve) => setTimeout(resolve, 5));

beforeEach(() => {
  calls.length = 0;
  hold = false;
});

test("the first start hands over what the web view kept, except sign-ins and keys", async () => {
  web.set("kode.stash", "[1]").set("__clerk_client_jwt", "token").set("kode-byok-key-openai", "sk").set("kontinueai.desktop-auth.pending", "{}");
  imported = false;
  await openDeviceStore();
  expect(calls[1]).toEqual({ command: "device_import", args: { entries: { "kode.stash": "[1]" } } });
  expect(deviceStore.getItem("kode.stash")).toBe("[1]");
  // Left in place, so an older version still finds it.
  expect(web.get("kode.stash")).toBe("[1]");
});

test("changes show at once and are sent in order, the newest last", async () => {
  hold = true;
  deviceStore.setItem("a", "1");
  deviceStore.setItem("a", "2");
  expect(deviceStore.getItem("a")).toBe("2");
  await settle();
  // One is on its way: the next ones wait for it and go together.
  deviceStore.setItem("a", "3");
  deviceStore.removeItem("kode.stash");
  await settle();
  expect(applied()).toEqual([{ a: "2" }]);
  hold = false;
  release?.();
  await settle();
  expect(applied()).toEqual([{ a: "2" }, { a: "3", "kode.stash": null }]);
  // Nothing changed: nothing to send.
  deviceStore.setItem("a", "3");
  await settle();
  expect(applied()).toHaveLength(2);
});
