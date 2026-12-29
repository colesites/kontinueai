// How text fields behave across the app.
//
// ⌘A / Ctrl+A selects the whole field here rather than leaving it to the menu
// bar, where the key can go to another webview in the window. Autocorrect,
// capitals and spelling marks stay off: messages are full of names, paths and
// commands. (macOS's own corrections are also off, in macos_webview.rs.)

import { invoke, isTauri } from "@tauri-apps/api/core";

type Field = HTMLInputElement | HTMLTextAreaElement;

const NOT_TEXT = new Set(["button", "checkbox", "color", "file", "image", "radio", "range", "reset", "submit"]);

function textField(target: EventTarget | null): Field | null {
  if (!(target instanceof Element) || target.closest(".monaco-editor, .xterm")) return null;
  if (target instanceof HTMLTextAreaElement) return target;
  return target instanceof HTMLInputElement && !NOT_TEXT.has(target.type) ? target : null;
}

export function isSelectAll(event: Pick<KeyboardEvent, "key" | "metaKey" | "ctrlKey" | "altKey" | "shiftKey">, mac: boolean) {
  const mod = mac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
  return mod && !event.altKey && !event.shiftKey && event.key.toLowerCase() === "a";
}

export function installTextFields() {
  const mac = /Mac/.test(navigator.userAgent);
  window.addEventListener(
    "keydown",
    (event) => {
      if (event.isComposing || !isSelectAll(event, mac)) return;
      const field = textField(event.target);
      if (!field) return;
      event.preventDefault();
      field.select();
    },
    { capture: true },
  );
  if (mac && isTauri()) {
    returnKeyboardFromBrowserTabs();
    handBackUnusedKeys();
  }
  document.addEventListener("focusin", (event) => {
    const field = textField(event.target);
    if (!field) return;
    for (const name of ["autocorrect", "autocapitalize"]) {
      if (!field.hasAttribute(name)) field.setAttribute(name, "off");
    }
    if (!field.hasAttribute("spellcheck")) field.setAttribute("spellcheck", "false");
  });
}

/**
 * A browser tab is its own webview and, once clicked, keeps macOS's keyboard
 * focus even after the app focuses one of its own fields from code. While this
 * page is not the one with the keyboard, a field gaining focus takes it back.
 */
function returnKeyboardFromBrowserTabs() {
  let elsewhere = !document.hasFocus();
  window.addEventListener("blur", () => {
    elsewhere = true;
  });
  window.addEventListener("focus", () => {
    elsewhere = false;
  });
  document.addEventListener("focusin", () => {
    if (elsewhere) void invoke("app_take_keyboard").catch(() => {});
  });
}

/** Keys that are only a modifier going down say nothing yet. */
const MODIFIERS = new Set(["Meta", "Control", "Alt", "Shift", "CapsLock", "Fn"]);

/**
 * On macOS the page gets ⌘ keys before the menu bar does, and WebKit never
 * passes on the ones it has no use for: Copy, Paste, Undo and the rest are menu
 * items, so they must be handed back (src-tauri/src/macos_webview.rs).
 */
function handBackUnusedKeys() {
  window.addEventListener(
    "keydown",
    (event) => {
      if ((!event.metaKey && !event.ctrlKey) || event.isComposing || MODIFIERS.has(event.key)) return;
      // After every other listener has had it, even when one stops it from spreading.
      setTimeout(() => {
        if (!event.defaultPrevented) void invoke("app_key_unused", { key: event.key }).catch(() => {});
      }, 0);
    },
    { capture: true },
  );
  // Keys typed in a frame (a PDF, a design) never reach this page.
  let framed = false;
  const check = () => {
    const now = document.activeElement instanceof HTMLIFrameElement;
    if (now === framed) return;
    framed = now;
    void invoke("app_menu_first", { on: now }).catch(() => {});
  };
  window.addEventListener("blur", () => setTimeout(check, 0));
  window.addEventListener("focus", check);
  document.addEventListener("focusin", check);
}
