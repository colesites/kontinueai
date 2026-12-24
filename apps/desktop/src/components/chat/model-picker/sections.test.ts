import { describe, expect, test } from "bun:test";
import { KODE_MODELS } from "@repo/ai/lib/kode";
import { AVAILABLE_MODELS } from "@repo/ai/lib/models";
import { type AnyModelOption, KODE_SECTION, pickerSections, searchSections, sectionGroups, shortName } from "./sections";

const agent = (instance: string, id: string, name: string, more: object = {}): AnyModelOption => ({ id: `cli:${instance}:${id}`, name, provider: instance === "claude" ? "anthropic" : instance, group: instance === "claude" ? "Claude Code" : instance, description: "", ...more });
const claude = [agent("claude", "opus-55", "Claude Opus 5.5"), agent("claude", "opus-56", "Claude Opus 5.6"), agent("claude", "opus-5", "Claude Opus 5", { older: true })];
const agents = [...claude, agent("opencode", "pickle", "Big Pickle")];

describe("model picker sections", () => {
  test("Kode: our models in one section, then one per agent in your order", () => {
    const sections = pickerSections([...KODE_MODELS, ...agents], "kode");
    expect(sections.map((section) => section.key)).toEqual([KODE_SECTION, "claude", "opencode"]);
    expect(sections[0].models).toHaveLength(KODE_MODELS.length);
    expect(sections[1].label).toBe("Claude Code");
  });

  test("Chat: one section per lab, ours first, and never a voice model", () => {
    const sections = pickerSections(AVAILABLE_MODELS, "chat");
    expect(sections[0].key).toBe("kontinue");
    expect(sections.some((section) => section.key === KODE_SECTION || section.instanceId)).toBe(false);
    expect(sections.flatMap((section) => section.models).some((model) => /realtime/.test(model.id))).toBe(false);
  });

  test("Kode's own list goes from light to ultra and keeps every model", () => {
    const [kode] = pickerSections(KODE_MODELS, "kode");
    const groups = sectionGroups(kode, { showOlder: false, needsUpdate: () => false });
    expect(groups.map((group) => group.label)).toEqual(["Light", "Standard", "Frontier", "Ultra"]);
    expect(groups.flatMap((group) => group.models)).toHaveLength(KODE_MODELS.length);
  });

  test("an agent's models that need an update come first, older ones stay folded", () => {
    const [section] = pickerSections(claude, "kode");
    const needsUpdate = (model: AnyModelOption) => model.id.endsWith("opus-56");
    const names = (showOlder: boolean) => sectionGroups(section, { showOlder, needsUpdate }).flatMap((group) => group.models.map((model) => model.name));
    expect(names(false)).toEqual(["Claude Opus 5.6", "Claude Opus 5.5"]);
    expect(names(true)).toEqual(["Claude Opus 5.6", "Claude Opus 5.5", "Claude Opus 5"]);
  });

  test("search looks through every section, by agent or by model", () => {
    const sections = pickerSections([...KODE_MODELS, ...agents], "kode");
    expect(searchSections(sections, "claude code opus").map((group) => group.models.length)).toEqual([3]);
    expect(searchSections(sections, "pickle").map((group) => group.label)).toEqual(["opencode"]);
    expect(searchSections(sections, "nothing like this")).toEqual([]);
  });

  test("the lab's name is left out beside its mark", () => {
    expect(shortName("Claude Opus 5.6")).toBe("Opus 5.6");
    expect(shortName("Claude")).toBe("Claude");
  });
});
