// Small pieces shared by the Agents page and an agent's own page.

import { type ReactNode, useEffect, useState } from "react";
import { ModelSelectorLogo } from "@/components/chat/ModelPickerPopover";
import { type CliStatus, type ProviderInstance, providerLogo } from "@/lib/kode-cli";
import { cn } from "@/lib/utils";
import { Row } from "../settings-ui";

export const field = "h-8 rounded-lg border border-edge-strong bg-pane px-3 text-label outline-none placeholder:text-faint focus:border-ring";

export function AgentTile({ instance, size = "md" }: { instance: ProviderInstance; size?: "md" | "lg" }) {
  const logo = providerLogo(instance);
  return (
    <span className={cn("relative grid shrink-0 place-items-center rounded-lg border border-edge bg-pane", size === "lg" ? "size-10" : "size-8")}>
      {logo ? <ModelSelectorLogo provider={logo} className={size === "lg" ? "size-5" : "size-4"} /> : <span className="size-3 rounded-sm bg-foreground/25" />}
      {instance.accent ? <span className="absolute -right-0.5 -bottom-0.5 size-2 rounded-full ring-2 ring-card" style={{ backgroundColor: instance.accent }} /> : null}
    </span>
  );
}

export type Standing = { text: string; tone: "ok" | "warn" | "bad" | "off" };
export const TONE = { ok: "text-muted-foreground", warn: "text-caution", bad: "text-danger", off: "text-faint" } as const;

export function standingOf(status: CliStatus | undefined, checking: boolean): Standing {
  if (!status) return { text: checking ? "Checking" : "Not checked", tone: "off" };
  if (!status.installed) return { text: status.error ?? "Not installed", tone: status.error ? "bad" : "off" };
  if (status.loggedIn === false) return { text: "Not signed in", tone: "warn" };
  return { text: status.loggedIn ? "Signed in" : "Installed", tone: "ok" };
}

/** A setting you type: saved when you leave the field or press Enter. */
export function TextRow({ label, description, value, placeholder, mono, onCommit }: { label: string; description?: ReactNode; value: string; placeholder?: string; mono?: boolean; onCommit: (value: string) => void }) {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  return (
    <Row label={label} description={description}>
      <input
        value={draft}
        aria-label={label}
        placeholder={placeholder}
        spellCheck={false}
        onChange={(event) => setDraft(event.target.value)}
        onBlur={() => draft.trim() !== value && onCommit(draft.trim())}
        onKeyDown={(event) => event.key === "Enter" && event.currentTarget.blur()}
        className={cn(field, "w-72", mono && "font-mono")}
      />
    </Row>
  );
}
