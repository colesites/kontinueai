// Plugins, Connectors: the apps your chats and agents can read and act on, the
// MCP servers they can use, and how other agents reach Kode.

import { useMutation, useQuery } from "convex/react";
import { Check, ChevronDown } from "lucide-react";

import { McpServers } from "@/components/settings/connectors/McpServers";
import { OutsideAgents } from "@/components/settings/connectors/OutsideAgents";
import { Card, openExternal, PillButton } from "@/components/settings/settings-ui";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { api } from "@/lib/convex-api";
import { cn } from "@/lib/utils";

const WEB_APP = "https://chat.kontinueai.com";

const APPS = [
  { provider: "github", name: "GitHub", description: "Repositories, issues and pull requests", logo: "/connectors/GitHub_dark.svg", mono: true },
  { provider: "gmail", name: "Gmail", description: "Read, search and draft email", logo: "/connectors/gmail.svg" },
  { provider: "google_calendar", name: "Google Calendar", description: "Events and availability", logo: "/connectors/google-calendar.svg" },
  { provider: "google_drive", name: "Google Drive", description: "Docs, Sheets and files", logo: "/connectors/google-drive.svg" },
  { provider: "notion", name: "Notion", description: "Pages and databases", logo: "/connectors/notion.svg" },
  { provider: "vercel", name: "Vercel", description: "Projects and deployments", logo: "/connectors/Vercel_dark.svg", mono: true },
  { provider: "todoist", name: "Todoist", description: "Tasks and projects", logo: "/connectors/todoist.svg" },
];

export function ConnectorsTab() {
  const connectors = useQuery(api.connectors.listConnectors, {});
  const disconnect = useMutation(api.connectors.disconnect);
  const connected = new Set((connectors ?? []).filter((item) => item.connected).map((item) => item.provider));

  return (
    <div className="mx-auto max-w-[840px]">
      <Card title="Apps">
        {APPS.map((app) => (
          <div key={app.provider} className="flex items-center gap-3.5 px-5 py-3">
            <img src={app.logo} alt="" className={cn("size-[18px] shrink-0 object-contain", app.mono && "invert dark:invert-0")} />
            <div className="min-w-0 flex-1">
              <p className="text-body font-medium">{app.name}</p>
              <p className="truncate text-label text-muted-foreground">{app.description}</p>
            </div>
            {connectors === undefined ? null : connected.has(app.provider) ? (
              <DropdownMenu>
                <DropdownMenuTrigger asChild>
                  <button type="button" className="flex h-7 items-center gap-1.5 rounded-lg px-2.5 text-label text-success row-hover">
                    <Check size={12} /> Connected <ChevronDown size={11} className="text-faint" />
                  </button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end">
                  <DropdownMenuItem variant="destructive" onClick={() => void disconnect({ provider: app.provider })}>
                    Disconnect
                  </DropdownMenuItem>
                </DropdownMenuContent>
              </DropdownMenu>
            ) : (
              <PillButton onClick={() => openExternal(`${WEB_APP}/api/connectors/${app.provider}/start`)}>Connect</PillButton>
            )}
          </div>
        ))}
      </Card>
      <McpServers />
      <OutsideAgents />
    </div>
  );
}
