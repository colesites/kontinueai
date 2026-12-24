// Settings, Usage: what is left of the plans your own agents run on, asked live
// from each agent on this Mac (agent_usage.rs). None of this counts toward
// Kontinue's limits, and asking uses none of the plan.

import { RefreshCw } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { ModelSelectorLogo } from "@/components/chat/ModelPickerPopover";
import { formatReset } from "@/components/usage/KodeUsageCard";
import { SpentRows } from "@/components/usage/SpentRows";
import { spentFrom, useAgentLedger } from "@/lib/agent-ledger";
import { type AgentUsage, cachedAgentUsage, readAgentUsage, type UsageAccount, usageAccount, usageDashboard, useSavedUsage } from "@/lib/agent-plan-usage";
import { updateSettings, useAppSettings } from "@/lib/app-settings";
import { cliNeedsLogin, providerLogo, useCliStore } from "@/lib/kode-cli";
import { formatActivity } from "@/lib/kode-import";
import { cn } from "@/lib/utils";
import { Card, LinkButton, PillButton, Row } from "./settings-ui";
import { Meter } from "./UsageSection";
import { thisComputer } from "@/lib/platform";

const LOGO: Record<string, string> = { claude: "anthropic", codex: "openai", cursor: "cursor" };

/** Two entries signed in to the same account are one plan. */
function mergeSameLogin(list: AgentUsage[]): AgentUsage[] {
  const out: AgentUsage[] = [];
  for (const item of list) {
    const same = item.email ? out.find((other) => other.kind === item.kind && other.email === item.email) : undefined;
    if (same) same.label = `${same.label}, ${item.label}`;
    else out.push({ ...item });
  }
  return out;
}

export function AgentPlanUsage() {
  const { kodeProviders, cursorUsage } = useAppSettings();
  const { statuses } = useCliStore();
  const ledger = useAgentLedger();
  const saved = useSavedUsage();
  const agents = kodeProviders.filter((provider) => provider.enabled);
  const signedOut = agents.filter((agent) => cliNeedsLogin(statuses, agent.id));
  const accounts = agents
    .filter((agent) => !signedOut.includes(agent))
    .map(usageAccount)
    .filter((account): account is UsageAccount => account !== null);
  const key = JSON.stringify([accounts, cursorUsage]);
  // The last answers show at once, then the live ones.
  const [usage, setUsage] = useState<AgentUsage[] | null>(() => {
    const cached = accounts.map((account) => cachedAgentUsage(account.id));
    return cached.every((known) => known !== undefined) ? cached.filter((known): known is AgentUsage => known !== null) : null;
  });
  const [loading, setLoading] = useState(false);
  // biome-ignore lint/correctness/useExhaustiveDependencies: the key holds the accounts
  const load = useCallback(async () => {
    setLoading(true);
    // Each shows as soon as it answers.
    await Promise.allSettled(
      accounts.map(async (account) => {
        const [read] = await readAgentUsage([account]);
        if (read) setUsage((known) => (known?.some((item) => item.id === read.id) ? known.map((item) => (item.id === read.id ? read : item)) : [...(known ?? []), read]));
      }),
    );
    setUsage((known) => known ?? []);
    setLoading(false);
  }, [key]);
  useEffect(() => {
    void load();
  }, [load]);

  const askCursor = !cursorUsage && agents.some((agent) => agent.kind === "cursor");
  const others = agents.filter((agent) => agent.kind === "acp");
  const limited = (usage ?? []).filter((item) => item.kind !== "opencode" && accounts.some((account) => account.id === item.id));
  if (!agents.length) return null;

  return (
    <Card
      title="Your agents"
      action={
        <LinkButton disabled={loading} onClick={() => void load()}>
          <RefreshCw size={12} className={cn(loading && "animate-spin")} /> {loading ? "Checking" : "Refresh"}
        </LinkButton>
      }
    >
      {usage === null && accounts.length ? <p className="px-5 py-3.5 text-body text-muted-foreground">Asking your agents</p> : null}
      {mergeSameLogin(limited).map((account) => (
        <div key={account.id} className="py-1.5">
          <div className="flex items-center gap-2.5 px-5 pt-2 pb-1">
            <ModelSelectorLogo provider={LOGO[account.kind]} className="size-4" />
            <span className="text-body font-medium">{account.label}</span>
            {account.plan ? <span className="text-label text-faint capitalize">{account.plan}</span> : null}
            <span className="ml-auto truncate text-label text-faint">{[account.email, account.live || !account.asOf ? null : `from ${formatActivity(account.asOf)}`].filter(Boolean).join(", ")}</span>
          </div>
          {account.limits.length ? (
            account.limits.map((limit) => {
              // A saved number from before its reset says nothing about now.
              const lapsed = !!limit.resetsAt && limit.resetsAt < Date.now();
              return <Meter key={limit.label} label={<span className="font-normal">{limit.label}</span>} detail={lapsed ? "Reset since the last check" : limit.resetsAt ? formatReset(limit.resetsAt) : undefined} percent={lapsed ? null : Math.max(0, Math.min(100, Math.round(limit.percent)))} />;
            })
          ) : (
            <p className="px-5 pb-2.5 text-label text-muted-foreground">{account.note ?? "No usage reported yet."}</p>
          )}
        </div>
      ))}
      {askCursor ? (
        <Row
          label={
            <>
              <ModelSelectorLogo provider="cursor" className="size-4" /> Cursor
            </>
          }
          description={`Kept on cursor.com. Kontinue can ask with the sign-in the Cursor app saved on ${thisComputer}, sent only to cursor.com.`}
        >
          <PillButton onClick={() => updateSettings({ cursorUsage: true })}>Show usage</PillButton>
        </Row>
      ) : null}
      {signedOut.map((agent) => (
        <Row
          key={agent.id}
          label={
            <>
              <ModelSelectorLogo provider={providerLogo(agent)} className="size-4" /> {agent.label}
            </>
          }
          description="Signed out. Sign in from Agents to see its limits."
        />
      ))}
      {others.map((agent) => {
        const own = saved.find((item) => item.id === agent.id)?.spent;
        return (
          <div key={agent.id} className="px-5 py-3.5">
            <p className="mb-2.5 flex items-center gap-2.5 text-body font-medium">
              <ModelSelectorLogo provider={providerLogo(agent)} className="size-4" /> {agent.label}
            </p>
            <SpentRows spent={own?.length ? own : spentFrom(ledger, agent.id, Date.now())} name={agent.label} counted={own?.length ? "agent" : "kontinue"} site={usageDashboard(agent)} />
          </div>
        );
      })}
    </Card>
  );
}
