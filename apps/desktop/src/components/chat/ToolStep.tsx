// What the agent did, one quiet line at a time.

import { BookOpen, Bot, Check, ChevronRight, FilePen, FileText, FolderOpen, Globe, Loader2, type LucideIcon, MessageCircleQuestion, Search, Terminal, Trash2, Wrench } from "lucide-react";
import { useState } from "react";
import type { KodeToolStep } from "@/lib/kode-agent";
import { useFanOuts } from "@/lib/kode-fanout";
import { cn } from "@/lib/utils";
import { FanOutGroup, hasFanOut } from "./FanOutGroup";
import { SubagentGroup, type SubagentItem } from "./SubagentGroup";

function shellCommand(step: KodeToolStep) {
  if (typeof step.args.command === "string" && step.args.command.trim()) {
    return step.args.command.trim();
  }
  if (step.description.startsWith("Run:")) {
    return step.description.slice(4).trim();
  }
  return null;
}

type StepStatus = "running" | "done" | "error" | "rejected";

function stepStatus(step: KodeToolStep): StepStatus {
  if (step.state === "running") return "running";
  if (step.state === "error") return "error";
  if (step.state === "rejected") return "rejected";
  return "done";
}

type Kind = "command" | "edit" | "delete" | "read" | "list" | "search" | "web" | "skill" | "agent" | "other";

function kindOf(name: string): Kind {
  const lower = name.toLowerCase();
  if (/^(task|agent|subagent)$|run_subagents/.test(lower)) return "agent";
  if (lower.startsWith("mcp__")) return "other";
  if (/fetch|web|url|browse/.test(lower)) return "web";
  if (/skill/.test(lower)) return "skill";
  if (/delete|remove/.test(lower)) return "delete";
  if (/edit|patch|str_replace|write|create/.test(lower)) return "edit";
  if (/search|grep|find/.test(lower)) return "search";
  if (/list|dir|glob|^ls$/.test(lower)) return "list";
  if (/read|view/.test(lower)) return "read";
  if (/command|bash|shell|exec|terminal/.test(lower)) return "command";
  return "other";
}

const ICON: Record<Kind, LucideIcon> = { command: Terminal, edit: FilePen, delete: Trash2, read: FileText, list: FolderOpen, search: Search, web: Globe, skill: BookOpen, agent: Bot, other: Wrench };

const some = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;
const DID: Record<Kind, (n: number) => string> = {
  command: (n) => `ran ${some(n, "command")}`,
  edit: (n) => `edited ${some(n, "file")}`,
  delete: (n) => `deleted ${some(n, "file")}`,
  read: (n) => `read ${some(n, "file")}`,
  list: (n) => `listed ${some(n, "folder")}`,
  search: (n) => `searched ${n === 1 ? "once" : `${n} times`}`,
  web: (n) => `opened ${some(n, "page")}`,
  skill: (n) => `used ${some(n, "skill")}`,
  agent: (n) => `started ${some(n, "agent")}`,
  other: (n) => `used ${some(n, "tool")}`,
};

/** "Ran 2 commands and read 1 file", in the order they first happened. */
export function whatTheyDid(steps: Pick<KodeToolStep, "name" | "args" | "description">[]): string {
  const counts = new Map<Kind, Set<string>>();
  steps.forEach((step, index) => {
    const kind = kindOf(step.name);
    const seen = counts.get(kind) ?? new Set();
    const path = kind === "edit" || kind === "read" || kind === "delete" ? (step.args?.path ?? step.args?.file_path) : null;
    // One file edited five times is one file.
    seen.add(typeof path === "string" ? path : String(index));
    counts.set(kind, seen);
  });
  const parts = [...counts].map(([kind, seen]) => DID[kind](seen.size));
  const last = parts.pop();
  if (!last) return "";
  const sentence = parts.length ? `${parts.join(", ")} and ${last}` : last;
  return sentence[0].toUpperCase() + sentence.slice(1);
}

const row = "flex min-h-6 max-w-full items-center gap-2 text-left text-body text-muted-foreground transition-colors";
const OUTPUT_BOX = "mt-1 mb-1.5 ml-[22px] max-h-60 overflow-auto rounded-xl border border-edge bg-raised px-3 py-2 font-mono text-label leading-5 whitespace-pre-wrap text-muted-foreground select-text [overflow-wrap:anywhere]";

function StepIcon({ status, icon: Icon }: { status?: StepStatus; icon: LucideIcon }) {
  return status === "running" ? <Loader2 size={14} strokeWidth={1.6} className="shrink-0 animate-spin" /> : <Icon size={14} strokeWidth={1.6} className="shrink-0" />;
}

/** Failing is often harmless (a guessed path), so it only gets a word. */
const Failed = () => <span className="shrink-0 text-label text-danger">failed</span>;

const Chevron = ({ open }: { open: boolean }) => <ChevronRight size={12} className={cn("shrink-0 text-faint transition-transform", open && "rotate-90")} />;

export function CommandBlock({ command, status, result }: { command: string; status?: StepStatus; result?: string }) {
  const [open, setOpen] = useState(false);
  return (
    <div>
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className={cn(row, "hover:text-foreground")}>
        <StepIcon status={status} icon={Terminal} />
        <span className="truncate font-mono text-label">{command.split("\n")[0] || command}</span>
        {status === "error" ? <Failed /> : null}
        <Chevron open={open} />
      </button>
      {open ? <pre className={OUTPUT_BOX}>{result ? `$ ${command}\n\n${result}` : `$ ${command}`}</pre> : null}
    </div>
  );
}

export function ToolStepView({ step }: { step: KodeToolStep; onApprove?: (id: string) => void; onReject?: (id: string) => void; onOptions?: (id: string, values: string[]) => void }) {
  const command = shellCommand(step);

  if (step.state === "pending-options" || step.state === "pending-approval") return null;

  const status = stepStatus(step);

  // A question you answered: show the question and your answer on one line.
  if (step.name === "ask_options" && step.result) {
    const answer = step.result.replace(/^User selected:\s*/, "").replace(/^User did not select anything\.?$/, "no answer");
    return (
      <div className={row}>
        <MessageCircleQuestion size={14} strokeWidth={1.6} className="shrink-0" />
        <span className="min-w-0 truncate">{step.description.replace(/`/g, "")}</span>
        <span className="shrink-0 text-foreground">{answer}</span>
      </div>
    );
  }

  // Kode's sub-agents: the live group while it's around this session.
  // Also through Kontinue's MCP server: "mcp__kontinue__run_subagents".
  if (/(^|__)run_subagents$/.test(step.name)) {
    return <RunSubagentsStep step={step} status={status} />;
  }

  if (command) {
    return <CommandBlock command={command} result={step.result} status={status} />;
  }

  return <ResultBlock name={step.name} description={step.description} result={step.result} status={status} />;
}

/** Everything that isn't a command: one row, with its result a click away. */
function ResultBlock({ name, description, result, status }: { name: string; description: string; result?: string; status: StepStatus }) {
  const [open, setOpen] = useState(false);
  const detail = typeof result === "string" && result.trim() ? result : null;
  return (
    <div>
      <button type="button" aria-expanded={detail ? open : undefined} disabled={!detail} onClick={() => setOpen(!open)} className={cn(row, detail && "hover:text-foreground")}>
        <StepIcon status={status} icon={ICON[kindOf(name)]} />
        <span className="truncate">{description}</span>
        {status === "error" ? <Failed /> : null}
        {detail ? <Chevron open={open} /> : null}
      </button>
      {open && detail ? <pre className={OUTPUT_BOX}>{detail}</pre> : null}
    </div>
  );
}

/** A stretch of finished work, as one line. */
function ToolStepGroup({ steps }: { steps: KodeToolStep[] }) {
  const [open, setOpen] = useState(false);
  const kinds = new Set(steps.map((step) => kindOf(step.name)));
  const failed = steps.filter((step) => step.state === "error").length;
  return (
    <div>
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className={cn(row, "hover:text-foreground")}>
        <StepIcon icon={kinds.size === 1 ? ICON[[...kinds][0]] : Wrench} />
        <span className="truncate">{whatTheyDid(steps)}</span>
        {failed ? <span className="shrink-0 text-label text-danger">{failed} failed</span> : <Check size={13} className="shrink-0 text-faint" />}
        <Chevron open={open} />
      </button>
      {open ? (
        <div className="ml-[6.5px] border-l border-edge pl-[15px]">
          {steps.map((step) => (
            <ToolStepView key={step.id} step={step} />
          ))}
        </div>
      ) : null}
    </div>
  );
}

function RunSubagentsStep({ step, status }: { step: KodeToolStep; status: StepStatus }) {
  const fanOuts = useFanOuts();
  if (hasFanOut(fanOuts, step.args.task)) return <FanOutGroup task={String(step.args.task)} />;
  return <ResultBlock name={step.name} description={step.description} result={step.result} status={status} />;
}

// ---------------------------------------------------------------------------
// Sub-agents inside a CLI agent's turn. Their steps arrive in the same stream,
// marked with the sub-agent they belong to: OpenCode sends "ses_…:call_…",
// and Claude Code's are marked "<Task tool id>:<id>" (cli_agents.rs). Only
// those two shapes count: other providers use ":" in ordinary ids
// ("functions.read_file:0").
// ---------------------------------------------------------------------------

const SUBAGENT_ID = /^((?:ses|toolu)_[A-Za-z0-9]+):./;

function subagentKey(step: KodeToolStep): string | null {
  return step.id.match(SUBAGENT_ID)?.[1] ?? null;
}

/** OpenCode prefixes each sub-agent step with its task: "Review app (Kimi): read". */
function splitTitle(description: string): [string | null, string] {
  const at = description.lastIndexOf(": ");
  return at > 0 ? [description.slice(0, at), description.slice(at + 2)] : [null, description];
}

type Entry = { kind: "step"; step: KodeToolStep } | { kind: "subagents"; items: SubagentItem[] };

/** Main steps in order, with every sub-agent's steps gathered into one group
 *  where the first of them appeared. */
export function withSubagents(steps: KodeToolStep[]): Entry[] {
  const byKey = new Map<string, KodeToolStep[]>();
  for (const step of steps) {
    const key = subagentKey(step);
    if (key) byKey.set(key, [...(byKey.get(key) ?? []), step]);
  }
  if (byKey.size === 0) return steps.map((step) => ({ kind: "step", step }));

  const parents = new Map(steps.filter((step) => byKey.has(step.id)).map((step) => [step.id, step]));
  const items: SubagentItem[] = [...byKey.entries()].map(([key, children]) => {
    const parent = parents.get(key);
    const [title] = splitTitle(children[0].description);
    const running = children.some((c) => c.state === "running") || parent?.state === "running";
    const failed = !running && (parent?.state === "error" || children.every((c) => c.state === "error"));
    const label = parent?.description || title || `Sub-agent ${key.slice(-6)}`;
    return {
      key,
      label,
      status: running ? "working" : failed ? "error" : "done",
      detail: `${children.length} step${children.length === 1 ? "" : "s"}`,
      children: (
        <ToolStepList
          steps={children.map((child) => ({ ...child, description: splitTitle(child.description)[1] }))}
        />
      ),
    };
  });

  const entries: Entry[] = [];
  let placed = false;
  for (const step of steps) {
    const isSub = subagentKey(step) !== null || parents.has(step.id);
    // OpenCode's own "subagent" launcher rows say nothing the group doesn't.
    const launcher = step.description === "subagent";
    if (isSub || launcher) {
      if (!placed) {
        entries.push({ kind: "subagents", items });
        placed = true;
      }
      continue;
    }
    entries.push({ kind: "step", step });
  }
  return entries;
}

/** The steps of a turn, with each sub-agent's gathered into one group. */
export function ToolStepList({ steps }: { steps: KodeToolStep[] }) {
  // Runs of plain steps stay together so same-tool calls still collapse.
  const blocks: ({ kind: "steps"; steps: KodeToolStep[] } | { kind: "subagents"; items: SubagentItem[] })[] = [];
  for (const entry of withSubagents(steps)) {
    const last = blocks[blocks.length - 1];
    if (entry.kind === "subagents") blocks.push(entry);
    else if (last?.kind === "steps") last.steps.push(entry.step);
    else blocks.push({ kind: "steps", steps: [entry.step] });
  }
  return (
    <div className="flex flex-col gap-0.5">
      {blocks.map((block, index) =>
        block.kind === "subagents" ? (
          <SubagentGroup key={`subagents-${index}`} items={block.items} />
        ) : (
          <PlainSteps key={block.steps[0].id} steps={block.steps} />
        ),
      )}
    </div>
  );
}

const finished = (step: KodeToolStep) => (step.state === "done" || step.state === "error") && step.name !== "ask_options" && !/(^|__)run_subagents$/.test(step.name);

/** Finished steps in a row become one line; what is running stays on its own. */
function PlainSteps({ steps }: { steps: KodeToolStep[] }) {
  const groups: KodeToolStep[][] = [];
  for (const step of steps) {
    const last = groups[groups.length - 1];
    if (last && finished(last[0]) && finished(step)) last.push(step);
    else groups.push([step]);
  }
  return groups.map((group) => (group.length > 1 ? <ToolStepGroup key={group[0].id} steps={group} /> : <ToolStepView key={group[0].id} step={group[0]} />));
}
