import { describe, expect, test } from "bun:test";
import { getDraft, getDraftChips, setDraft, setDraftChips } from "./kode-drafts";

describe("composer drafts", () => {
  test("each thread keeps its own text, attachments and chips", () => {
    setDraft("kode:a", "half a thought", [{ id: "f1" }]);
    setDraftChips("kode:a", [{ name: "review" }]);
    setDraft("kode:b", "another", []);
    expect(getDraft("kode:a")).toEqual({ text: "half a thought", attachments: [{ id: "f1" }] });
    expect(getDraft("kode:b")).toEqual({ text: "another", attachments: [] });
    expect(getDraftChips("kode:a")).toEqual([{ name: "review" }]);
    expect(getDraftChips("kode:b")).toEqual([]);
    expect(getDraft("kode:new:none").text).toBe("");
  });

  test("sending (an empty draft) clears it", () => {
    setDraft("kode:c", "send me", [{ id: "x" }]);
    setDraft("kode:c", "", []);
    expect(getDraft("kode:c")).toEqual({ text: "", attachments: [] });
  });
});

test("text from another screen lands in one thread's draft only", async () => {
  const { getDraft, onDraftReplaced, replaceDraft, setDraft } = await import("./kode-drafts");
  setDraft("kode:other", "half written", []);
  const seen: string[] = [];
  const stop = onDraftReplaced((key) => seen.push(key));
  replaceDraft("kode:new:p1", "Build the design");
  stop();
  replaceDraft("kode:new:p1", "Again");
  expect(seen).toEqual(["kode:new:p1"]);
  expect(getDraft("kode:new:p1").text).toBe("Again");
  expect(getDraft("kode:other").text).toBe("half written");
});
