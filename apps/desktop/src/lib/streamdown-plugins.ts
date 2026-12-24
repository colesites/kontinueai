import { cjk } from "@streamdown/cjk";
import { createCodePlugin } from "@streamdown/code";
import { math } from "@streamdown/math";
import { codeThemeDark, codeThemeLight } from "./code-theme";

const code = createCodePlugin({ themes: [codeThemeLight, codeThemeDark] });

export const streamdownPlugins = { cjk, code, math };

let mermaidPluginPromise: Promise<typeof import("@streamdown/mermaid")> | null = null;

export function loadMermaidPlugin() {
  mermaidPluginPromise ??= import("@streamdown/mermaid");
  return mermaidPluginPromise;
}
