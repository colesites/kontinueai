import { type ReactNode, useEffect, useRef, useState } from "react";
import { Terminal, type ITheme } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import "@xterm/xterm/css/xterm.css";
import { Plus, X } from "lucide-react";
import { useAppSettings } from "@/lib/app-settings";
import { FILE_DRAG_TYPE } from "@/lib/kode-panel";
import { cn } from "@/lib/utils";
import { clipboardText, isNativePasteKey } from "@/lib/native-paste";
import { envVarsFor } from "@/lib/kode-environments";
import type { TerminalRun } from "@/lib/kode-panel";
import {
  errorText,
  isPanelResizing,
  killTerminal,
  onPanelResize,
  resizeTerminal,
  spawnTerminal,
  writeTerminal,
} from "./panel-api";

type Session = {
  key: number;
  /** Shown as "Terminal N"; the lowest number not in use. */
  number: number;
  cwd: string | null;
  /** Set by the user (double-click the tab), or what a script is called. */
  name?: string;
  /** Run as soon as the shell is ready. */
  command?: string;
  /** Set by the shell through its title escape sequence. */
  shellTitle?: string;
};

const DARK_THEME: ITheme = {
  background: "#000000",
  foreground: "#e4e4e7",
  cursor: "#ececef",
  cursorAccent: "#000000",
  selectionBackground: "rgba(98, 174, 255, 0.3)",
  black: "#18181b",
  brightBlack: "#52525b",
  red: "#f87171",
  brightRed: "#fca5a5",
  green: "#4ade80",
  brightGreen: "#86efac",
  yellow: "#facc15",
  brightYellow: "#fde047",
  blue: "#60a5fa",
  brightBlue: "#93c5fd",
  magenta: "#f59a84",
  brightMagenta: "#ffb9a8",
  cyan: "#22d3ee",
  brightCyan: "#67e8f9",
  white: "#d4d4d8",
  brightWhite: "#fafafa",
};

const LIGHT_THEME: ITheme = {
  background: "#ffffff",
  foreground: "#27272a",
  cursor: "#1a1a1d",
  cursorAccent: "#ffffff",
  selectionBackground: "rgba(74, 144, 226, 0.25)",
  black: "#27272a",
  red: "#dc2626",
  green: "#16a34a",
  yellow: "#ca8a04",
  blue: "#2563eb",
  magenta: "#b23a22",
  cyan: "#0891b2",
  white: "#71717a",
};

const isDark = () => document.documentElement.classList.contains("dark");

export function TerminalTab({ projectPath, visible, run, actions, onEmpty }: { projectPath: string | null; visible: boolean; /** Opens another shell that runs this. */ run?: TerminalRun & { nonce: number }; /** At the right end of the tab row. */ actions?: ReactNode; /** The last terminal was closed. */ onEmpty?: () => void }) {
  const [sessions, setSessions] = useState<Session[]>([]);
  const [activeKey, setActiveKey] = useState<number | null>(null);
  const [renaming, setRenaming] = useState<number | null>(null);
  const nextKey = useRef(1);
  const activeRef = useRef(activeKey);
  activeRef.current = activeKey;

  const addSession = (run?: TerminalRun) => {
    const key = nextKey.current++;
    setSessions((current) => {
      // Reuse the lowest free number, so closing Terminal 2 frees "2".
      const used = new Set(current.map((s) => s.number));
      let number = 1;
      while (used.has(number)) number++;
      return [...current, { key, number, cwd: projectPath, name: run?.name, command: run?.command }];
    });
    setActiveKey(key);
  };

  const closeSession = (key: number) => {
    if (sessions.length === 1 && sessions[0].key === key) onEmpty?.();
    setSessions((current) => {
      const index = current.findIndex((s) => s.key === key);
      if (index === -1) return current;
      const next = current.filter((s) => s.key !== key);
      if (activeRef.current === key) {
        // Activate the neighbour, like browser tabs.
        setActiveKey((next[index] ?? next[index - 1])?.key ?? null);
      }
      return next;
    });
  };

  const updateSession = (key: number, patch: Partial<Session>) =>
    setSessions((current) => current.map((s) => (s.key === key ? { ...s, ...patch } : s)));

  // Never empty while it is shown.
  const opening = useRef(false);
  const ran = useRef(0);
  // biome-ignore lint/correctness/useExhaustiveDependencies: once per request
  useEffect(() => {
    if (!run || ran.current === run.nonce) return;
    ran.current = run.nonce;
    opening.current = true;
    addSession(run);
  }, [run?.nonce]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: addSession only reads refs
  useEffect(() => {
    if (sessions.length > 0) opening.current = false;
    else if (visible && !opening.current) {
      opening.current = true;
      addSession();
    }
  }, [visible, sessions.length]);

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex h-9 shrink-0 items-center gap-1 pr-1.5 pl-2">
        <div role="tablist" aria-label="Terminals" className="no-scrollbar flex min-w-0 items-center gap-0.5 overflow-x-auto">
          {sessions.map((session) => {
            const title = sessionTitle(session);
            const active = session.key === activeKey;
            return (
              <div
                key={session.key}
                className={cn("group/term relative flex h-6 shrink-0 items-center rounded-md text-label transition-colors", active ? "bg-selected text-foreground" : "text-muted-foreground row-hover hover:text-foreground")}
              >
                {renaming === session.key ? (
                  <span className="px-2">
                    <RenameInput
                      initial={session.name ?? title}
                      onDone={(name) => {
                        if (name !== null) updateSession(session.key, { name: name || undefined });
                        setRenaming(null);
                      }}
                    />
                  </span>
                ) : (
                  <button type="button" role="tab" aria-selected={active} title={title} className="h-full max-w-40 truncate pr-6 pl-2" onClick={() => setActiveKey(session.key)} onDoubleClick={() => setRenaming(session.key)}>
                    {title}
                  </button>
                )}
                <button
                  type="button"
                  aria-label={`Close ${title}`}
                  onClick={() => closeSession(session.key)}
                  className={cn("absolute right-1 grid size-4 place-items-center rounded text-faint hover:text-foreground focus-visible:opacity-100", active ? "opacity-100" : "opacity-0 group-hover/term:opacity-100")}
                >
                  <X size={11} />
                </button>
              </div>
            );
          })}
        </div>
        <button type="button" title="New terminal" aria-label="New terminal" onClick={() => addSession()} className="grid size-6 shrink-0 place-items-center rounded-md text-faint row-hover hover:text-foreground">
          <Plus size={14} />
        </button>
        <div className="min-w-2 flex-1" />
        {actions}
      </div>

      <div className="relative min-h-0 flex-1">
        {sessions.map((session) => (
          <TerminalView
            key={session.key}
            cwd={session.cwd}
            command={session.command}
            visible={visible && session.key === activeKey}
            onTitle={(shellTitle) => updateSession(session.key, { shellTitle })}
            onExit={() => closeSession(session.key)}
          />
        ))}
      </div>
    </div>
  );
}

/** A name the user typed wins over the title the shell sets. */
function sessionTitle(session: Session) {
  return session.name ?? session.shellTitle ?? `Terminal ${session.number}`;
}

/** Inline tab rename: Enter saves, Escape cancels, an empty name resets. */
function RenameInput({ initial, onDone }: { initial: string; onDone: (name: string | null) => void }) {
  const [value, setValue] = useState(initial);
  const done = useRef(false);
  const finish = (name: string | null) => {
    if (done.current) return;
    done.current = true;
    onDone(name);
  };
  return (
    <input
      autoFocus
      value={value}
      aria-label="Terminal name"
      onFocus={(e) => e.currentTarget.select()}
      onChange={(e) => setValue(e.target.value)}
      onBlur={() => finish(value.trim())}
      onKeyDown={(e) => {
        if (e.key === "Enter") finish(value.trim());
        else if (e.key === "Escape") finish(null);
      }}
      className="w-28 bg-transparent text-label text-foreground outline-none"
    />
  );
}

export function TerminalView({
  cwd,
  command,
  visible,
  onTitle,
  onExit,
}: {
  cwd: string | null;
  /** Typed in and run once the shell is ready. */
  command?: string;
  visible: boolean;
  onTitle?: (title: string) => void;
  onExit: () => void;
}) {
  const hostRef = useRef<HTMLDivElement>(null);
  const termRef = useRef<Terminal | null>(null);
  const fitRef = useRef<FitAddon | null>(null);
  const ptyRef = useRef<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const settings = useAppSettings();
  const copyOnSelect = useRef(settings.terminalCopyOnSelect);
  copyOnSelect.current = settings.terminalCopyOnSelect;
  const callbacks = useRef({ onTitle, onExit });
  callbacks.current = { onTitle, onExit };

  useEffect(() => {
    const host = hostRef.current;
    if (!host) return;
    const term = new Terminal({
      fontFamily: '"SF Mono", Menlo, Monaco, "JetBrains Mono", monospace',
      fontSize: settings.terminalFontSize,
      lineHeight: 1.25,
      cursorBlink: true,
      cursorStyle: settings.terminalCursor,
      allowProposedApi: true,
      scrollback: settings.terminalScrollback,
      theme: isDark() ? DARK_THEME : LIGHT_THEME,
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.open(host);
    termRef.current = term;
    fitRef.current = fit;
    try {
      fit.fit();
    } catch {
      // Not laid out yet; the resize observer will fit it.
    }

    let disposed = false;
    // The shell prints its prompt when it is ready to be typed into.
    let pending = command;
    const runCommand = () => {
      if (!pending || ptyRef.current === null) return;
      const line = `${pending}\r`;
      pending = undefined;
      const id = ptyRef.current;
      window.setTimeout(() => void writeTerminal(id, line), 120);
    };
    let printed = false;
    spawnTerminal({
      cwd,
      env: envVarsFor(cwd),
      cols: term.cols,
      rows: term.rows,
      onData: (data) => {
        term.write(data);
        printed = true;
        runCommand();
      },
      onExit: () => !disposed && callbacks.current.onExit(),
    })
      .then((id) => {
        if (disposed) {
          void killTerminal(id);
          return;
        }
        ptyRef.current = id;
        if (printed) runCommand();
      })
      .catch((err) => setError(errorText(err)));

    // ⌘V reads the clipboard natively, so it pastes even when WebKit's own
    // paste would go to a browser tab or ask first.
    term.attachCustomKeyEventHandler((event) => {
      if (event.type !== "keydown" || !isNativePasteKey(event)) return true;
      event.preventDefault();
      void clipboardText().then((text) => {
        if (text && !disposed) term.paste(text);
      });
      return false;
    });

    const input = term.onData((data) => {
      if (ptyRef.current !== null) void writeTerminal(ptyRef.current, data);
    });
    const title = term.onTitleChange((value) => value && callbacks.current.onTitle?.(value.slice(0, 32)));
    const resize = term.onResize(({ cols, rows }) => {
      if (ptyRef.current !== null) void resizeTerminal(ptyRef.current, cols, rows);
    });

    const selection = term.onSelectionChange(() => {
      if (copyOnSelect.current && term.hasSelection()) void navigator.clipboard.writeText(term.getSelection()).catch(() => {});
    });

    const refit = () => {
      if (host.offsetWidth > 0 && host.offsetHeight > 0) {
        try {
          fit.fit();
        } catch {
          // ignore transient layout states
        }
      }
    };
    // Refitting redraws the terminal and resizes the shell, so skip it while
    // the panel is dragged and fit once on release.
    const observer = new ResizeObserver(() => {
      if (!isPanelResizing()) refit();
    });
    observer.observe(host);
    const stopPanelResize = onPanelResize((resizing) => {
      if (!resizing) refit();
    });

    // Follow light/dark theme switches.
    const themeObserver = new MutationObserver(() => {
      term.options.theme = isDark() ? DARK_THEME : LIGHT_THEME;
    });
    themeObserver.observe(document.documentElement, { attributes: true, attributeFilter: ["class"] });

    return () => {
      disposed = true;
      observer.disconnect();
      stopPanelResize();
      themeObserver.disconnect();
      input.dispose();
      selection.dispose();
      title.dispose();
      resize.dispose();
      if (ptyRef.current !== null) void killTerminal(ptyRef.current);
      // xterm measures itself once more right after it opens, and throws if it
      // is gone by then.
      window.setTimeout(() => term.dispose());
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [cwd]);

  // Settings → Terminal and editor, on terminals that are already open.
  const { terminalFontSize, terminalCursor, terminalScrollback } = settings;
  useEffect(() => {
    const term = termRef.current;
    if (!term) return;
    Object.assign(term.options, { fontSize: terminalFontSize, cursorStyle: terminalCursor, scrollback: terminalScrollback });
    const host = hostRef.current;
    if (host && host.offsetWidth > 0 && host.offsetHeight > 0) fitRef.current?.fit();
  }, [terminalFontSize, terminalCursor, terminalScrollback]);

  useEffect(() => {
    if (!visible) return;
    const id = requestAnimationFrame(() => {
      try {
        fitRef.current?.fit();
      } catch {
        // ignore
      }
      termRef.current?.focus();
    });
    return () => cancelAnimationFrame(id);
  }, [visible]);

  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: a drop target for files; their paths can be typed too
    <div
      onDragOver={(event) => {
        if (!event.dataTransfer.types.includes(FILE_DRAG_TYPE)) return;
        event.preventDefault();
        event.dataTransfer.dropEffect = "copy";
      }}
      onDrop={(event) => {
        const data = event.dataTransfer.getData(FILE_DRAG_TYPE);
        if (!data) return;
        event.preventDefault();
        const { path } = JSON.parse(data) as { path: string };
        termRef.current?.paste(`${/^[\w./@+-]+$/.test(path) ? path : `'${path.replaceAll("'", "'\\''")}'`} `);
        termRef.current?.focus();
      }}
      className={cn("absolute inset-0 px-3 pt-1 pb-2", !visible && "invisible")}
    >
      {error ? <p className="py-2 text-label text-danger">{error}</p> : null}
      <div ref={hostRef} className="h-full w-full" />
    </div>
  );
}
