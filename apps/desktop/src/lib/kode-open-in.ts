// Editors and terminals on this computer that can open a project folder
// (src-tauri/src/open_in.rs), and the one you used last.

import { deviceStore } from "@/lib/device-store";
import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";

const NAMES: Record<string, string> = {
  cursor: "Cursor",
  vscode: "VS Code",
  "vscode-insiders": "VS Code Insiders",
  windsurf: "Windsurf",
  zed: "Zed",
  sublime: "Sublime Text",
  webstorm: "WebStorm",
  intellij: "IntelliJ IDEA",
  pycharm: "PyCharm",
  goland: "GoLand",
  rustrover: "RustRover",
  "android-studio": "Android Studio",
  xcode: "Xcode",
  ghostty: "Ghostty",
  iterm: "iTerm",
  warp: "Warp",
  terminal: "Terminal",
};
const TERMINALS = new Set(["ghostty", "iterm", "warp", "terminal"]);
const LAST = "kontinue.open-in";

export type OpenInApp = { id: string; name: string; terminal: boolean };

let found: Promise<OpenInApp[]> | null = null;

export function useOpenIn(): { apps: OpenInApp[]; preferred: OpenInApp | null; open: (app: OpenInApp, path: string) => Promise<void> } {
  const [apps, setApps] = useState<OpenInApp[]>([]);
  const [last, setLast] = useState(() => deviceStore.getItem(LAST));
  useEffect(() => {
    let live = true;
    found ??= invoke<string[]>("open_in_apps").then(
      (ids) => ids.map((id) => ({ id, name: NAMES[id] ?? id, terminal: TERMINALS.has(id) })),
      () => [],
    );
    void found.then((next) => live && setApps(next));
    return () => {
      live = false;
    };
  }, []);
  return {
    apps,
    preferred: apps.find((app) => app.id === last) ?? apps[0] ?? null,
    open: (app, path) => {
      deviceStore.setItem(LAST, app.id);
      setLast(app.id);
      return invoke("open_in_app", { app: app.id, path });
    },
  };
}
