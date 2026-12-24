import { describe, expect, test } from "bun:test";
import { eventToKeys, findConflicts, formatKeys, keyLabel, keyNames, keyText, normalizeKeys, resolveBindings } from "./kode-keybindings";

const event = (key: string, code: string, mods: Partial<Record<"metaKey" | "ctrlKey" | "altKey" | "shiftKey", boolean>> = {}) => ({
  key,
  code,
  metaKey: false,
  ctrlKey: false,
  altKey: false,
  shiftKey: false,
  ...mods,
});

describe("keybindings", () => {
  test("normalizes bindings", () => {
    expect(normalizeKeys("Shift+Cmd+K")).toBe("mod+shift+k");
    expect(normalizeKeys("ctrl+alt+p")).toBe("ctrl+alt+p");
    expect(normalizeKeys("mod+shift")).toBeNull();
  });

  test("turns events into bindings on mac and elsewhere", () => {
    expect(eventToKeys(event("@", "Digit2", { metaKey: true, shiftKey: true }), true)).toBe("mod+shift+2");
    expect(eventToKeys(event("j", "KeyJ", { ctrlKey: true }), false)).toBe("mod+j");
    expect(eventToKeys(event("j", "KeyJ", { ctrlKey: true }), true)).toBe("ctrl+j");
    expect(eventToKeys(event("Shift", "ShiftLeft", { shiftKey: true }), true)).toBeNull();
  });

  test("formats and finds conflicts", () => {
    expect(formatKeys("mod+shift+k", true)).toEqual(["⌘", "⇧", "K"]);
    expect(formatKeys("mod+,", false)).toEqual(["Ctrl", ","]);
    const bindings = resolveBindings({ "kode.newChat": "mod+j" });
    expect(findConflicts("kode.newChat", "mod+j", bindings)).toEqual(["app.panel"]);
    expect(findConflicts("kode.newChat", "", bindings)).toEqual([]);
  });
});

test("keys read the way each system writes them", () => {
  expect(keyLabel("mod+shift+k", true)).toBe("⌘⇧K");
  expect(keyLabel("mod+shift+k", false)).toBe("Ctrl+Shift+K");
  expect(keyLabel("", false)).toBe("");
  expect(keyNames(["⇧", "⌘", "L"], false)).toEqual(["Ctrl", "Shift", "L"]);
  expect(keyNames(["⌃", "Space"], false)).toEqual(["Ctrl", "Space"]);
  expect(keyText("Undo (⇧⌘Z to redo)", false)).toBe("Undo (Ctrl+Shift+Z to redo)");
  expect(keyText("Move line up (⌥↓ down, add ⇧ to copy)", false)).toBe("Move line up (Alt+↓ down, add Shift to copy)");
  expect(keyText("⇧Tab to switch modes", false)).toBe("Shift+Tab to switch modes");
  expect(keyText("⌘ Enter", false)).toBe("Ctrl+Enter");
  expect(keyText("⌘ Enter", true)).toBe("⌘ Enter");
});
