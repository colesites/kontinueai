// Which tab the Plugins screen opens on, for links that mean one of them
// ("Manage connectors", /skills).

export type PluginsTabId = "plugins" | "skills" | "connectors";

let next: PluginsTabId = "plugins";

export function setPluginsTab(tab: PluginsTabId) {
  next = tab;
}

export function takePluginsTab(): PluginsTabId {
  const tab = next;
  next = "plugins";
  return tab;
}
