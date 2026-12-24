// What the model picker's rail is made of. In Kode: Kontinue's own coding
// models, then each agent on this computer. In Chat: one section per lab. The
// two never share a list, since chat and coding run different models.

import type { KodeModelOption } from "@repo/ai/lib/kode";
import type { ModelOption } from "@repo/ai/lib/models";
import { type CliModelOption, parseCliModelId } from "@/lib/kode-cli";

export type AnyModelOption = ModelOption | KodeModelOption | CliModelOption;
export type PickerSection = { key: string; label: string; logo: string; instanceId: string | null; models: AnyModelOption[] };
export type PickerGroup = { label: string | null; logo?: string; models: AnyModelOption[] };

export const KODE_SECTION = "kode";

const LABS: [id: string, name: string][] = [
  ["kontinue", "Kontinue"],
  ["anthropic", "Anthropic"],
  ["openai", "OpenAI"],
  ["google", "Google"],
  ["xai", "xAI"],
  ["deepseek", "DeepSeek"],
  ["moonshotai", "Moonshot AI"],
  ["zai", "Z.ai"],
  ["alibaba", "Alibaba"],
  ["minimax", "MiniMax"],
  ["mistral", "Mistral"],
  ["perplexity", "Perplexity"],
];
const labRank = (provider: string) => {
  const at = LABS.findIndex(([id]) => id === provider.toLowerCase());
  return at === -1 ? LABS.length : at;
};

const TIERS: [KodeModelOption["tier"], string][] = [
  ["light", "Light"],
  ["standard", "Standard"],
  ["frontier", "Frontier"],
  ["ultra", "Ultra"],
];
const tierOf = (model: AnyModelOption) => ("tier" in model ? TIERS.findIndex(([tier]) => tier === model.tier) : -1);

/** Voice models live in the voice screen, not in a list you type to. */
const isVoice = (model: AnyModelOption) => ("modality" in model && model.modality === "realtime") || /realtime|-live|\/live$/i.test(model.id);

export function pickerSections(models: readonly AnyModelOption[], surface: "kode" | "chat"): PickerSection[] {
  const sections = new Map<string, PickerSection>();
  const add = (key: string, about: Omit<PickerSection, "key" | "models">, model: AnyModelOption) => {
    const section = sections.get(key) ?? { key, ...about, models: [] };
    section.models.push(model);
    sections.set(key, section);
  };
  for (const model of models) {
    if (isVoice(model)) continue;
    const cli = parseCliModelId(model.id);
    if (cli) add(cli.instanceId, { label: ("group" in model && model.group) || cli.instanceId, logo: model.provider, instanceId: cli.instanceId }, model);
    else if (surface === "kode") add(KODE_SECTION, { label: "Kode", logo: "kontinue", instanceId: null }, model);
    else add(model.provider, { label: LABS[labRank(model.provider)]?.[1] ?? model.provider, logo: model.provider, instanceId: null }, model);
  }
  const list = [...sections.values()];
  // Lightest first, and the same lab order inside each tier.
  sections.get(KODE_SECTION)?.models.sort((a, b) => tierOf(a) - tierOf(b) || labRank(a.provider) - labRank(b.provider));
  // Agents keep the order of your list, after ours.
  const rank = (section: PickerSection) => (section.instanceId ? 1000 : section.key === KODE_SECTION ? -1 : labRank(section.key));
  return list.sort((a, b) => rank(a) - rank(b));
}

/** One section's models under their headings: Kode's by tier, an agent's with the ones it can't run yet first. */
export function sectionGroups(section: PickerSection, options: { showOlder: boolean; needsUpdate: (model: AnyModelOption) => boolean }): PickerGroup[] {
  if (section.key === KODE_SECTION) {
    return TIERS.map(([, label], tier) => ({ label, models: section.models.filter((model) => tierOf(model) === tier) }))
      .concat({ label: "Other", models: section.models.filter((model) => tierOf(model) === -1) })
      .filter((group) => group.models.length > 0);
  }
  const isOld = (model: AnyModelOption) => "older" in model && model.older === true;
  const current = section.models.filter((model) => !isOld(model));
  const groups: PickerGroup[] = [{ label: null, models: [...current.filter(options.needsUpdate), ...current.filter((model) => !options.needsUpdate(model))] }];
  if (options.showOlder) groups.push({ label: null, models: section.models.filter(isOld) });
  return groups.filter((group) => group.models.length > 0);
}

export function searchSections(sections: readonly PickerSection[], query: string): PickerGroup[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  return sections
    .map((section) => ({
      label: section.label,
      logo: section.logo,
      models: section.models.filter((model) => {
        const text = `${model.name} ${section.label} ${model.provider} ${model.id}`.toLowerCase();
        return words.every((word) => text.includes(word));
      }),
    }))
    .filter((group) => group.models.length > 0);
}

/** "Claude Opus 5.6" is "Opus 5.6" beside the Claude mark. */
export const shortName = (name: string) => name.replace(/^Claude (?=\S)/, "");
