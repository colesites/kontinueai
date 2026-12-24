// Editor themes: the app's own syntax colours (lib/code-theme.ts) on the
// app's own surfaces, so the editor looks like part of it.

import { useSyncExternalStore } from "react";
import type { ThemeRegistrationRaw } from "shiki/types";
import { codeThemeDark, codeThemeLight } from "@/lib/code-theme";
import { monaco } from "./monaco";
import { applyTextMateTheme, refreshTokens } from "./textmate";

export type ThemeMode = "light" | "dark";

const themes: Record<ThemeMode, ThemeRegistrationRaw> = { dark: codeThemeDark, light: codeThemeLight };

const HEX = /^#([0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})$/i;

let probe: CanvasRenderingContext2D | null = null;

/** Resolve a CSS color (var, rgba, oklch) to #rrggbb, painted over `under`. */
function cssColor(value: string, under = "#000000"): string {
  probe ??= Object.assign(document.createElement("canvas"), { width: 1, height: 1 }).getContext("2d", {
    willReadFrequently: true,
  });
  if (!probe) return under;
  probe.clearRect(0, 0, 1, 1);
  probe.fillStyle = under;
  probe.fillRect(0, 0, 1, 1);
  probe.fillStyle = value;
  probe.fillRect(0, 0, 1, 1);
  const [r, g, b] = probe.getImageData(0, 0, 1, 1).data;
  return `#${[r, g, b].map((n) => n.toString(16).padStart(2, "0")).join("")}`;
}

function cssVar(name: string, fallback: string, under?: string): string {
  const raw = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  return raw ? cssColor(raw, under) : fallback;
}

/** `#rrggbb` + alpha (0-1) → `#rrggbbaa`. */
function alpha(hex: string, amount: number): string {
  return `${hex.slice(0, 7)}${Math.round(amount * 255)
    .toString(16)
    .padStart(2, "0")}`;
}

/** Icons in suggestions and Go to Symbol: things that run, types, and the rest. */
function symbolColors(runs: string, types: string, rest: string): Record<string, string> {
  const paint = (color: string, kinds: string[]) => Object.fromEntries(kinds.map((kind) => [`symbolIcon.${kind}Foreground`, color]));
  return {
    ...paint(runs, ["function", "method", "constructor", "event"]),
    ...paint(types, ["class", "interface", "enumerator", "enumeratorMember", "struct", "typeParameter", "module", "namespace", "package"]),
    ...paint(rest, ["array", "boolean", "color", "constant", "field", "file", "folder", "key", "keyword", "null", "number", "object", "operator", "property", "reference", "snippet", "string", "text", "unit", "variable"]),
  };
}

/** Nested brackets, told apart without the usual pink. */
function bracketColors(dark: boolean): Record<string, string> {
  const three = dark ? ["#d9b44a", "#6cb6ff", "#6fcf97"] : ["#8a6100", "#0969da", "#1a7f37"];
  return Object.fromEntries(Array.from({ length: 6 }, (_, i) => [`editorBracketHighlight.foreground${i + 1}`, three[i % 3] ?? ""]));
}

let current: ThemeMode | null = null;
let applied = "vs";
const themeListeners = new Set<() => void>();

/** The Monaco theme in use, for editors that need its name. */
export function useThemeName(): string {
  return useSyncExternalStore(
    (listener) => {
      themeListeners.add(listener);
      return () => themeListeners.delete(listener);
    },
    () => applied,
  );
}
let pending: Promise<void> | null = null;

export function currentThemeMode(): ThemeMode {
  return document.documentElement.classList.contains("dark") ? "dark" : "light";
}

/** Define and apply the theme for the app's current light/dark mode. */
export function applyTheme(mode: ThemeMode = currentThemeMode()): Promise<void> {
  if (mode === current && pending) return pending;
  current = mode;
  pending = (async () => {
    const theme = themes[mode];
    const dark = mode === "dark";
    const background = cssVar("--pane", dark ? "#000000" : "#ffffff");
    const foreground = theme.colors?.["editor.foreground"] ?? (dark ? "#e6edf3" : "#1f2328");
    const accent = cssVar("--ring", dark ? "#62aeff" : "#4a90e2", background);
    const muted = cssVar("--muted-foreground", dark ? "#a2a2aa" : "#5d5d65", background);
    const popover = cssVar("--popover", dark ? "#232325" : "#ffffff", background);
    const edge = cssVar("--edge-strong", dark ? "#3a3a3c" : "#d2d2d4", background);

    const colors: Record<string, string> = {};
    for (const [key, value] of Object.entries(theme.colors ?? {})) {
      if (typeof value === "string" && HEX.test(value)) colors[key] = value;
    }
    Object.assign(colors, {
      "editor.background": background,
      "editorGutter.background": background,
      "minimap.background": background,
      "editorStickyScroll.background": background,
      "editorStickyScrollHover.background": alpha(foreground, 0.05),
      "editor.lineHighlightBackground": alpha(foreground, dark ? 0.04 : 0.035),
      "editor.lineHighlightBorder": "#00000000",
      "editorLineNumber.foreground": alpha(muted, 0.55),
      "editorLineNumber.activeForeground": foreground,
      "editorCursor.foreground": foreground,
      "editor.selectionBackground": alpha(accent, dark ? 0.32 : 0.22),
      "editor.inactiveSelectionBackground": alpha(accent, dark ? 0.16 : 0.12),
      "editor.selectionHighlightBackground": alpha(accent, dark ? 0.16 : 0.12),
      "editor.wordHighlightBackground": alpha(foreground, 0.08),
      "editor.wordHighlightStrongBackground": alpha(accent, 0.16),
      "editor.findMatchBackground": alpha(accent, 0.45),
      "editor.findMatchHighlightBackground": alpha(accent, 0.2),
      "editorIndentGuide.background1": alpha(foreground, dark ? 0.07 : 0.08),
      "editorIndentGuide.activeBackground1": alpha(foreground, dark ? 0.2 : 0.22),
      "editorWhitespace.foreground": alpha(muted, 0.35),
      "editorRuler.foreground": alpha(foreground, 0.08),
      "editorWidget.background": popover,
      "editorWidget.border": edge,
      "editorSuggestWidget.background": popover,
      "editorSuggestWidget.border": edge,
      "editorSuggestWidget.selectedBackground": alpha(accent, dark ? 0.22 : 0.12),
      "editorHoverWidget.background": popover,
      "editorHoverWidget.border": edge,
      "quickInput.background": popover,
      "quickInputTitle.background": popover,
      "quickInputList.focusBackground": alpha(foreground, dark ? 0.1 : 0.07),
      "quickInputList.focusForeground": foreground,
      "quickInputList.focusIconForeground": foreground,
      "pickerGroup.foreground": muted,
      "pickerGroup.border": edge,
      "input.background": background,
      "input.border": edge,
      "input.foreground": foreground,
      "input.placeholderForeground": muted,
      "inputOption.activeBackground": alpha(foreground, 0.12),
      "inputOption.activeBorder": "#00000000",
      "inputOption.activeForeground": foreground,
      "list.activeSelectionBackground": alpha(foreground, dark ? 0.12 : 0.09),
      "list.activeSelectionForeground": foreground,
      "list.inactiveSelectionBackground": alpha(foreground, dark ? 0.08 : 0.06),
      "list.hoverBackground": alpha(foreground, 0.05),
      "list.highlightForeground": accent,
      "list.focusHighlightForeground": accent,
      // Find All References, opened inside the file.
      "peekView.border": edge,
      "peekViewTitle.background": popover,
      "peekViewTitleLabel.foreground": foreground,
      "peekViewTitleDescription.foreground": muted,
      "peekViewEditor.background": popover,
      "peekViewEditorGutter.background": popover,
      "peekViewEditorStickyScroll.background": popover,
      "peekViewEditor.matchHighlightBackground": alpha(accent, 0.28),
      "peekViewResult.background": popover,
      "peekViewResult.fileForeground": foreground,
      "peekViewResult.lineForeground": muted,
      "peekViewResult.matchHighlightBackground": alpha(accent, 0.28),
      "peekViewResult.selectionBackground": alpha(foreground, 0.1),
      "peekViewResult.selectionForeground": foreground,
      ...symbolColors(accent, dark ? "#e0a458" : "#a35f00", muted),
      ...bracketColors(dark),
      "focusBorder": alpha(accent, 0.6),
      "scrollbar.shadow": "#00000000",
      "scrollbarSlider.background": alpha(foreground, dark ? 0.12 : 0.14),
      "scrollbarSlider.hoverBackground": alpha(foreground, dark ? 0.2 : 0.22),
      "scrollbarSlider.activeBackground": alpha(accent, 0.45),
      "editorOverviewRuler.border": "#00000000",
      "editorOverviewRuler.wordHighlightForeground": alpha(muted, 0.5),
      "editorOverviewRuler.wordHighlightStrongForeground": alpha(muted, 0.7),
      "editorOverviewRuler.wordHighlightTextForeground": alpha(muted, 0.5),
      "editorOverviewRuler.selectionHighlightForeground": alpha(muted, 0.5),
      "editorOverviewRuler.rangeHighlightForeground": "#00000000",
      "editorOverviewRuler.findMatchForeground": alpha(accent, 0.7),
      "editorOverviewRuler.bracketMatchForeground": alpha(muted, 0.5),
      "minimapSlider.background": alpha(foreground, 0.06),
      "minimapSlider.hoverBackground": alpha(foreground, 0.1),
      "minimapSlider.activeBackground": alpha(foreground, 0.14),
    });

    const encodedTokensColors = applyTextMateTheme(theme, foreground);
    const name = `kontinue-${mode}`;
    monaco.editor.defineTheme(name, {
      base: dark ? "vs-dark" : "vs",
      inherit: false,
      rules: [],
      encodedTokensColors,
      colors,
    });
    monaco.editor.setTheme(name);
    refreshTokens();
    applied = name;
    for (const listener of themeListeners) listener();
  })();
  return pending;
}

let watching = false;

/** Follow the app's light/dark switch. */
export function followAppTheme() {
  if (watching) return;
  watching = true;
  const observer = new MutationObserver(() => {
    const mode = currentThemeMode();
    if (mode !== current) void applyTheme(mode);
  });
  observer.observe(document.documentElement, { attributes: true, attributeFilter: ["class"] });
}
