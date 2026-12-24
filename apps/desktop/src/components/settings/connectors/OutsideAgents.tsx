// Kode runs its own MCP server, so Claude Code, Codex or anything that speaks
// MCP can list projects, start threads and hand work over to it.

import { Check, Copy } from "lucide-react";
import { useEffect, useState } from "react";

import { Card, Segmented } from "@/components/settings/settings-ui";
import { mcpServerCommand } from "@/lib/kode-orchestration";

const quote = (path: string) => (/[\s"'$]/.test(path) ? `"${path.replace(/"/g, '\\"')}"` : path);

export function OutsideAgents() {
  const [server, setServer] = useState<{ command: string; args: string[] } | null>(null);
  const [client, setClient] = useState<"claude" | "codex" | "json">("claude");
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    void mcpServerCommand().then(setServer);
  }, []);
  if (!server) return null;
  const snippet = {
    claude: `claude mcp add --scope user kontinue -- ${quote(server.command)} ${server.args.join(" ")}`,
    codex: `# ~/.codex/config.toml\n[mcp_servers.kontinue]\ncommand = ${JSON.stringify(server.command)}\nargs = ${JSON.stringify(server.args)}`,
    json: JSON.stringify({ mcpServers: { kontinue: server } }, null, 2),
  }[client];

  return (
    <Card title="Reach Kode from other agents">
      <div className="space-y-3 px-5 py-4">
        <div className="flex items-center gap-3">
          <p className="min-w-0 flex-1 text-body text-muted-foreground">They can list your projects, start threads and hand work over.</p>
          <Segmented
            value={client}
            options={[
              { value: "claude", label: "Claude Code" },
              { value: "codex", label: "Codex" },
              { value: "json", label: "Any other" },
            ]}
            onChange={setClient}
          />
        </div>
        <div className="relative rounded-xl border border-edge bg-pane">
          <pre className="py-3 pr-11 pl-3.5 font-mono text-label leading-relaxed break-words whitespace-pre-wrap">{snippet}</pre>
          <button
            type="button"
            aria-label="Copy"
            title="Copy"
            onClick={() =>
              void navigator.clipboard.writeText(snippet).then(() => {
                setCopied(true);
                window.setTimeout(() => setCopied(false), 1500);
              })
            }
            className="absolute top-2 right-2 grid size-7 place-items-center rounded-lg bg-pane text-faint row-hover hover:text-foreground"
          >
            {copied ? <Check size={13} /> : <Copy size={13} />}
          </button>
        </div>
      </div>
    </Card>
  );
}
