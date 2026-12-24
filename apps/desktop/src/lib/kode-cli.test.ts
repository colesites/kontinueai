import { expect, test } from "bun:test";
import { withVariable } from "./kode-cli";

test("sets a variable the way each terminal writes it", () => {
  expect(withVariable("CODEX_HOME", "~/.codex-work", "codex", false)).toBe("CODEX_HOME=~/.codex-work codex");
  expect(withVariable("CODEX_HOME", "/my files/codex", "codex", false)).toBe("CODEX_HOME='/my files/codex' codex");
  expect(withVariable("CODEX_HOME", "~/.codex-work", "codex", true)).toBe('$env:CODEX_HOME="$HOME/.codex-work"; codex');
  expect(withVariable("CODEX_HOME", "C:\\my files\\it's", "codex", true)).toBe("$env:CODEX_HOME='C:\\my files\\it''s'; codex");
});
