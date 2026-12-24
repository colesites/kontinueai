// What an agent used lately, for agents without a limit to show.

import { openUrl } from "@tauri-apps/plugin-opener";
import { ExternalLink } from "lucide-react";
import type { Spent } from "@/lib/agent-plan-usage";
import { spentLong, windowName } from "@/lib/agent-spent";

export function SpentRows({ spent, name, counted, site }: { spent: Spent[]; name: string; counted: "agent" | "kontinue"; site: { name: string; url: string } | null }) {
  return (
    <div className="space-y-2.5">
      {spent.length ? (
        spent.map((entry) => (
          <div key={entry.days} className="flex justify-between gap-3 text-label">
            <span className="shrink-0">{windowName(entry.days)}</span>
            <span className="tnum truncate text-muted-foreground">{spentLong(entry)}</span>
          </div>
        ))
      ) : (
        <p className="text-label text-muted-foreground">Nothing sent to {name} yet.</p>
      )}
      <p className="text-label text-faint">
        {counted === "agent" ? `Everything ${name} did on this computer.` : `Counted by Kontinue. ${name} doesn't tell other apps how much of your plan is left.`}
      </p>
      {site ? (
        <button type="button" onClick={() => void openUrl(site.url)} className="flex items-center gap-1.5 text-label text-muted-foreground hover:text-foreground">
          {site.name} website <ExternalLink size={11} />
        </button>
      ) : null}
    </div>
  );
}
