// Syntax colours for code shown line by line (diffs). Chat code blocks and the
// editor have their own.

import { codeThemeDark, codeThemeLight } from "@/lib/code-theme";
import { detectLanguage } from "@/components/editor/monaco/languages";

export type Token = { text: string; style: Record<string, string> };

/** Editor language ids that have another name in the highlighter. */
const NAMES: Record<string, string> = { typescriptreact: "tsx", javascript: "jsx", shell: "bash", ignore: "ini", dotenv: "dotenv", "git-commit": "git-commit" };
const MAX_CHARS = 200_000;

/** Tokens for each line, or null when the language isn't known. */
export async function highlightLines(path: string, lines: string[]): Promise<Token[][] | null> {
  const id = detectLanguage(path);
  if (id === "plaintext") return null;
  const code = lines.join("\n");
  if (code.length > MAX_CHARS) return null;
  const shiki = await import("shiki");
  const lang = NAMES[id] ?? id;
  if (!(lang in shiki.bundledLanguages)) return null;
  const { tokens } = await shiki.codeToTokens(code, {
    lang: lang as keyof typeof shiki.bundledLanguages,
    themes: { light: codeThemeLight, dark: codeThemeDark },
    defaultColor: false,
  });
  return tokens.map((line) => line.map((token) => ({ text: token.content, style: (token.htmlStyle ?? {}) as Record<string, string> })));
}
