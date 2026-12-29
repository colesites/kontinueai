const DSML_LINE = /^[ \t]*<\s*\/?\s*[｜|]\s*DSML\s*[｜|][^\n]*$/gm;

/** Saved replies from before the native parser existed can hold leftover
 *  DeepSeek tool markup (`<｜DSML｜function_calls>` lines). Drop those lines
 *  for display, keeping the prose around them. */
export function stripLeftoverToolMarkup(text: string): string {
  if (!/DSML/.test(text)) return text;
  return text.replace(DSML_LINE, "").replace(/\n{3,}/g, "\n\n").trim();
}
