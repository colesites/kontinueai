// ⌘V that doesn't depend on WebKit's paste. On macOS the menu's Paste goes to
// whichever webview AppKit thinks has the keyboard (a browser tab can keep
// it), and WebKit's own clipboard read asks first with a "Paste" bubble. The
// editor and terminal read the clipboard natively instead.

import { invoke, isTauri } from "@tauri-apps/api/core";

const MAC = typeof navigator !== "undefined" && /Mac/.test(navigator.userAgent);

/** Plain ⌘V (macOS only: elsewhere the webview pastes fine on its own). */
export function isNativePasteKey(event: Pick<KeyboardEvent, "key" | "metaKey" | "ctrlKey" | "altKey" | "shiftKey">): boolean {
  return MAC && isTauri() && event.metaKey && !event.ctrlKey && !event.altKey && !event.shiftKey && event.key.toLowerCase() === "v";
}

/** Plain text on the clipboard, or null when there is none. */
export async function clipboardText(): Promise<string | null> {
  if (!isTauri()) return null;
  return invoke<string | null>("clipboard_read_text").catch(() => null);
}
