import { monaco } from "./monaco";

export const SCRIPT_LANGUAGES = ["typescript", "typescriptreact", "javascript"] as const;

export function isScriptLanguage(id: string) {
  return (SCRIPT_LANGUAGES as readonly string[]).includes(id);
}

export function fileUri(root: string, rel: string): monaco.Uri {
  return monaco.Uri.file(`${root.replace(/\/$/, "")}/${rel}`);
}
