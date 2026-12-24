// Words that differ between macOS, Windows and Linux.

import { isMac } from "@/lib/kode-keybindings";

export { isMac };
export const isWindows = typeof navigator !== "undefined" && /Win/.test(navigator.platform || navigator.userAgent);

/** "on this Mac", "on this computer". */
export const thisComputer = isMac ? "this Mac" : "this computer";
export const showInFolder = isMac ? "Show in Finder" : isWindows ? "Show in File Explorer" : "Show in the file manager";
export const theTrash = isWindows ? "the Recycle Bin" : "the Trash";
