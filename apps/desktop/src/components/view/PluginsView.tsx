// Plugins: packages of commands, skills and connectors, and each of those on
// their own.

import { useState } from "react";
import { Page, PageTab } from "@/components/layout/ViewHeader";
import { ConnectorsTab } from "@/components/settings/connectors/ConnectorsTab";
import { PluginsTab } from "@/components/settings/CustomizeSection";
import { SkillsSection } from "@/components/settings/SkillsSection";
import { usePlugins } from "@/lib/kode-plugins";
import { takePluginsTab, type PluginsTabId } from "@/lib/plugins-tab";

export default function PluginsView() {
  const [tab, setTab] = useState<PluginsTabId>(takePluginsTab);
  const installed = usePlugins().length;
  return (
    <Page
      title="Plugins"
      count={installed}
      tabs={
        <>
          <PageTab active={tab === "plugins"} onClick={() => setTab("plugins")}>
            Plugins
          </PageTab>
          <PageTab active={tab === "skills"} onClick={() => setTab("skills")}>
            Skills
          </PageTab>
          <PageTab active={tab === "connectors"} onClick={() => setTab("connectors")}>
            Connectors and MCP
          </PageTab>
        </>
      }
    >
      <div className="mx-auto w-full max-w-[1120px] px-6 pt-5 pb-12">
        {tab === "plugins" ? <PluginsTab /> : tab === "skills" ? <SkillsSection /> : <ConnectorsTab />}
      </div>
    </Page>
  );
}
