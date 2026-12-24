import { expect, test } from "bun:test";
import { claimEditor, runEditorAction } from "./editor-commands";

test("menu actions go to the editor in front", () => {
  const ran: string[] = [];
  const editor = (name: string) => ({ run: (action: string) => (ran.push(`${name}:${action}`), true) });
  expect(runEditorAction("save")).toBe(false);
  const closeA = claimEditor(editor("a"));
  const closeB = claimEditor(editor("b"));
  // Closing the one behind doesn't take it away from the one in front.
  closeA();
  expect(runEditorAction("save")).toBe(true);
  closeB();
  expect(runEditorAction("save")).toBe(false);
  expect(ran).toEqual(["b:save"]);
});
