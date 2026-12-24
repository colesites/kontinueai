// Opening an agent: as a chat, or in its own interface in a terminal tab
// (Settings, Agents: "Open agents as", and per agent).

import { type AppSettings, type ProviderInstance, useAppSettings } from "./app-settings";
import { DRAFT_KEY, setChatPrefs } from "./kode-chat-prefs";
import { cliPickerModels, getProvider, loadInstanceModels, parseCliModelId, providerLogo, terminalCommand, updateProvider, useCliStore } from "./kode-cli";
import { openTab } from "./kode-panes";
import { useKodeWorkspace } from "./kode-workspace";

export function opensInTerminal(instance: ProviderInstance, settings: Pick<AppSettings, "openAgentsAs">): boolean {
  return (instance.openAs ?? settings.openAgentsAs) === "terminal" && terminalCommand(instance) !== null;
}

/** Turn an agent on or off. ACP agents list their models from a session; that starts here. */
export function setEnabled(instance: ProviderInstance, on: boolean) {
  updateProvider(instance.id, { enabled: on });
  const latest = getProvider(instance.id);
  if (on && latest?.kind === "acp") void loadInstanceModels(latest);
}

export function useOpenAgent() {
  const { folders, kodeChats, activeChatId, draftProjectId, activeTab, newChat, setActiveTab } = useKodeWorkspace();
  const settings = useAppSettings();
  const store = useCliStore();
  const installed = (instance: ProviderInstance) => !!store.statuses?.some((status) => status.instance === instance.id && status.installed);
  const here = (kodeChats.find((chat) => chat.id === activeChatId)?.projectId ?? draftProjectId) || null;

  const inTerminal = (instance: ProviderInstance, projectId: string | null): boolean => {
    const command = terminalCommand(instance);
    const root = folders.find((folder) => folder.id === projectId)?.path;
    if (!command || !root) return false;
    setActiveTab("kode");
    openTab("terminal", { kind: "terminal", root, name: instance.label, command, logo: providerLogo(instance) });
    return true;
  };

  return {
    /** Agents that are on and installed, for menus. */
    agents: settings.kodeProviders.filter((instance) => instance.enabled && installed(instance)),
    opensInTerminal: (instance: ProviderInstance) => opensInTerminal(instance, settings),
    open: (instance: ProviderInstance, as: "chat" | "terminal", projectId = here) => {
      if (as === "terminal" && inTerminal(instance, projectId)) return;
      newChat(projectId);
      const model = cliPickerModels(settings, store).find((option) => parseCliModelId(option.id)?.instanceId === instance.id);
      if (model) setChatPrefs(DRAFT_KEY, { modelId: model.id });
    },
    /** A new thread the way your default agent opens. In Chat it is always a chat. */
    start: (projectId?: string | null) => {
      const agent = parseCliModelId(settings.defaultKodeModel);
      const instance = agent && activeTab !== "home" ? getProvider(agent.instanceId, settings) : undefined;
      if (instance && installed(instance) && opensInTerminal(instance, settings) && inTerminal(instance, projectId === undefined ? here : projectId)) return;
      newChat(projectId);
    },
  };
}
