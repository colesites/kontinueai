// Runs what's picked in the menu bar (src-tauri/src/menu.rs). Items with a
// keyboard shortcut run the same handler the shortcut does; the menu also
// shows the user's own shortcuts from Settings → Keyboard shortcuts.

import { useEffect, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { openUrl } from "@tauri-apps/plugin-opener";
import { useTheme } from "@/components/theme/theme-provider";
import { getSettings } from "@/lib/app-settings";
import { runEditorAction } from "@/lib/editor-commands";
import {
  onKeybindingsPaused,
  ranFromKeyboard,
  resolveBindings,
  runCommand,
  subscribeBindings,
} from "@/lib/kode-keybindings";
import { openPanel } from "@/lib/kode-panel";
import { type KodeTab, useKodeWorkspace } from "@/lib/kode-workspace";
import { checkForUpdates } from "@/lib/updater";

const HELP_URL = "https://kontinueai.com";
const RELEASES_URL = "https://github.com/colesites/kontinueai/releases";
const SUPPORT_URL = "mailto:support@kontinueai.com?subject=Kontinue%20AI%20desktop";

/** Commands of the Kode screen: picked from the menu elsewhere, they go there first. */
const IN_KODE = new Set(["kode.newChat", "kode.reopenTab", "kode.snapshot", "file.goTo", "pane.terminal", "pane.browser", "pane.splitRight", "pane.splitDown", "app.terminal"]);

/** Wait for React to render a tab switch before running something that depends on it. */
const afterRender = (run: () => void) => requestAnimationFrame(() => requestAnimationFrame(run));

function syncAccelerators(paused = false) {
  const bindings = resolveBindings();
  if (paused) for (const id of Object.keys(bindings)) bindings[id] = "";
  void invoke("menu_set_accelerators", { bindings }).catch(() => {});
}

export function MenuBridge() {
  const workspace = useKodeWorkspace();
  const { setTheme } = useTheme();
  // The listener is set up once; read the latest workspace through a ref.
  const latest = useRef({ workspace, setTheme });
  latest.current = { workspace, setTheme };

  useEffect(() => {
    syncAccelerators();
    const offBindings = subscribeBindings(() => syncAccelerators());
    const offPaused = onKeybindingsPaused((paused) => syncAccelerators(paused));
    return () => {
      offBindings();
      offPaused();
    };
  }, []);

  useEffect(() => {
    const unlisten = listen<string>("menu-action", ({ payload: id }) => {
      const { workspace: ws, setTheme: applyTheme } = latest.current;

      if (id.startsWith("cmd:")) {
        const command = id.slice(4);
        // Some systems deliver a shortcut to both the page and the menu.
        if (ranFromKeyboard(command)) return;
        // No tab to close here: ⌘W closes the window, like in a browser.
        if (command === "kode.closeTab") {
          if (!runCommand(command)) void getCurrentWindow().close();
          return;
        }
        if (command === "kode.snapshot" && !getSettings().snapshotsEnabled) {
          ws.openSettings("snapshots");
          return;
        }
        if (IN_KODE.has(command)) {
          if (ws.activeTab !== "kode" || ws.isSettingsOpen) {
            ws.setActiveTab("kode");
            afterRender(() => runCommand(command));
            return;
          }
        }
        // The shortcut toggles settings; the menu item only opens them.
        if (command === "app.settings" && ws.isSettingsOpen) return;
        runCommand(command);
        return;
      }

      if (id.startsWith("go:")) {
        ws.setActiveTab(id.slice(3) as KodeTab);
        return;
      }
      if (id.startsWith("edit:") || id === "app:save") {
        // The file in front, not one behind another screen.
        if (ws.activeTab === "kode" && !ws.isSettingsOpen) runEditorAction(id === "app:save" ? "kontinue.save" : id.slice(5));
        return;
      }

      switch (id) {
        case "app:agents":
          ws.openSettings("providers");
          break;
        case "app:changes":
        case "app:review":
          ws.setActiveTab("kode");
          afterRender(() => openPanel(id === "app:review" ? "review" : "changes"));
          break;
        case "app:new-chat":
          // A thread in the project you're in, or a chat from the other screens.
          ws.newChat();
          break;
        case "app:open-project":
          ws.setActiveTab("kode");
          void ws.importFolder();
          break;
        case "app:theme-system":
          applyTheme("system");
          break;
        case "app:theme-light":
          applyTheme("light");
          break;
        case "app:theme-dark":
          applyTheme("dark");
          break;
        case "app:check-updates":
          void checkForUpdates({ interactive: true });
          break;
        case "app:shortcuts":
          ws.openSettings("shortcuts");
          break;
        case "app:help":
          void openUrl(HELP_URL);
          break;
        case "app:whats-new":
          void openUrl(RELEASES_URL);
          break;
        case "app:report":
          void openUrl(SUPPORT_URL);
          break;
      }
    });
    return () => {
      void unlisten.then((off) => off());
    };
  }, []);

  return null;
}
