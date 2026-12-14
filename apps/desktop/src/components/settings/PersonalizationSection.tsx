// Settings → Personalization: who you are and how Kode should respond (sent to
// every model and agent), project instruction files, memory across chats, and
// the commands you allowed without asking.
import { useState } from "react";
import { Plus, Trash2 } from "lucide-react";
import { Switch } from "@/components/ui/switch";
import { updateSettings, useAppSettings } from "@/lib/app-settings";
import { addMemory, clearMemories, MAX_MEMORY_CHARS, removeMemory, updateMemory, useMemories, type MemoryEntry } from "@/lib/kode-memory";
import { PROJECT_INSTRUCTION_FILES, RESPONSE_STYLES, type ResponseStyle } from "@/lib/kode-personal";
import { removeAllowRule } from "@/lib/kode-permissions";
import { savePersonalization } from "@/lib/kode-personal-sync";
import { Card, Empty, LinkButton, PillButton, Row, Select, TextField } from "./settings-ui";

const AREA =
  "kontinue-3d w-full resize-y rounded-[16px] bg-transparent px-3.5 py-2.5 text-body outline-none placeholder:text-muted-foreground/50";

const folderName = (path: string) => path.replace(/\/+$/, "").split("/").pop() || path;

const errorText = (error: unknown) => (error instanceof Error ? error.message : String(error));

const SOURCE_LABEL: Record<MemoryEntry["source"], string> = {
  you: "added by you",
  kode: "saved by Kode",
  auto: "learned from chats",
};

function MemoryRow({ entry, onError }: { entry: MemoryEntry; onError: (message: string) => void }) {
  const [editing, setEditing] = useState(false);
  const [text, setText] = useState(entry.text);
  return (
    <div className="flex items-start gap-3 px-5 py-2.5">
      {editing ? (
        <input
          autoFocus
          value={text}
          maxLength={MAX_MEMORY_CHARS}
          onChange={(e) => setText(e.target.value)}
          onBlur={() => {
            setEditing(false);
            if (text.trim() !== entry.text) void updateMemory(entry.id, text).catch((e) => onError(errorText(e)));
          }}
          onKeyDown={(e) => {
            if (e.key === "Enter") e.currentTarget.blur();
            if (e.key === "Escape") {
              setText(entry.text);
              setEditing(false);
            }
          }}
          className="kontinue-3d h-8 min-w-0 flex-1 rounded-full bg-transparent px-3.5 text-body outline-none"
        />
      ) : (
        <button
          type="button"
          onClick={() => setEditing(true)}
          title="Click to edit"
          className="min-w-0 flex-1 cursor-text py-1 text-left text-body text-foreground/90"
        >
          {entry.text}
          <span className="ml-2 text-caption text-muted-foreground">
            {SOURCE_LABEL[entry.source]}
          </span>
        </button>
      )}
      <button
        type="button"
        onClick={() => void removeMemory(entry.id).catch((e) => onError(errorText(e)))}
        aria-label="Forget this"
        title="Forget this"
        className="mt-1 shrink-0 cursor-pointer text-muted-foreground transition-colors hover:text-rose-500"
      >
        <Trash2 size={14} />
      </button>
    </div>
  );
}

export function PersonalizationSection() {
  const settings = useAppSettings();
  const memories = useMemories();
  const [draft, setDraft] = useState("");
  const [saving, setSaving] = useState(false);
  const [memoryError, setMemoryError] = useState<string | null>(null);

  const groups = new Map<string, MemoryEntry[]>();
  for (const entry of memories) groups.set(entry.scope, [...(groups.get(entry.scope) ?? []), entry]);
  const scopes = [...groups.keys()].sort((a, b) => (a === "global" ? -1 : b === "global" ? 1 : a.localeCompare(b)));

  const addDraft = async () => {
    setSaving(true);
    setMemoryError(null);
    try {
      if (await addMemory(draft, "global", "you")) setDraft("");
    } catch (error) {
      setMemoryError(errorText(error));
    } finally {
      setSaving(false);
    }
  };
  const forget = (scope?: string) => void clearMemories(scope).catch((e) => setMemoryError(errorText(e)));

  return (
    <>
      <Card title="About you">
        <Row label="What should Kode call you?">
          <TextField
            value={settings.personalName}
            onChange={(value) => savePersonalization({ personalName: value })}
            placeholder="Your name"
            className="w-56"
          />
        </Row>
        <div className="space-y-2 px-5 py-3.5">
          <p className="text-body font-medium text-foreground/90">What should Kode know about you?</p>
          <textarea
            value={settings.personalAbout}
            onChange={(e) => savePersonalization({ personalAbout: e.target.value })}
            rows={3}
            placeholder="Your role, experience, the stack you work in. For example: Senior frontend developer, mostly React and TypeScript, new to Rust."
            className={AREA}
          />
        </div>
        <div className="space-y-2 px-5 py-3.5">
          <p className="text-body font-medium text-foreground/90">How should Kode respond?</p>
          <textarea
            value={settings.personalInstructions}
            onChange={(e) => savePersonalization({ personalInstructions: e.target.value })}
            rows={3}
            placeholder="For example: Use bun, not npm. Prefer small focused commits. Explain risky changes before making them."
            className={AREA}
          />
          <p className="text-caption text-muted-foreground">
            Sent with every message, to Kode's models and your own agents (Claude Code, Codex, Cursor and others), and
            shared with Kontinue on the web and your phone.
          </p>
        </div>
        <Row
          label="Response style"
          description={RESPONSE_STYLES.find((s) => s.value === settings.responseStyle)?.hint}
        >
          <Select<ResponseStyle>
            value={settings.responseStyle}
            options={RESPONSE_STYLES.map(({ value, label, hint }) => ({ value, label, description: hint }))}
            onChange={(value) => savePersonalization({ responseStyle: value })}
          />
        </Row>
      </Card>

      <Card title="Project instructions">
        <Row
          label="Follow project instruction files"
          description={`Kode's own models read ${PROJECT_INSTRUCTION_FILES.join(", ")} from the project folder, like Claude Code reads CLAUDE.md and Codex reads AGENTS.md. Your own agents already read theirs.`}
        >
          <Switch
            checked={settings.kodeProjectInstructions}
            onCheckedChange={(checked) => updateSettings({ kodeProjectInstructions: checked })}
          />
        </Row>
      </Card>

      <Card
        title="Memory"
        action={
          memories.length ? (
            <LinkButton onClick={() => forget()}>
              <Trash2 size={12} /> Forget all
            </LinkButton>
          ) : null
        }
      >
        <Row
          label="Use memory"
          description="Kode remembers your preferences and project facts across chats, with every model and agent. The same memory as Kontinue on the web and your phone."
        >
          <Switch checked={settings.kodeMemory} onCheckedChange={(checked) => updateSettings({ kodeMemory: checked })} />
        </Row>
        <Row
          label="Let Kode save memories"
          description='Kode saves things you say should last ("remember…", "always use bun"). Off: only what you add here.'
        >
          <Switch
            checked={settings.kodeMemorySave}
            disabled={!settings.kodeMemory}
            onCheckedChange={(checked) => updateSettings({ kodeMemorySave: checked })}
          />
        </Row>
        <div className="flex items-center gap-2 px-5 py-3">
          <TextField
            value={draft}
            onChange={setDraft}
            placeholder="Add a memory for all chats…"
            className="min-w-0 flex-1"
          />
          <PillButton onClick={() => void addDraft()} disabled={!draft.trim() || saving}>
            <Plus size={13} /> Add
          </PillButton>
        </div>
        {memoryError ? <p className="px-5 pb-3 text-label text-rose-500">{memoryError}</p> : null}
        {memories.length === 0 ? (
          <Empty title="Nothing remembered yet">Kode saves memories as you work, or add your own above.</Empty>
        ) : (
          scopes.map((scope) => (
            <div key={scope} className="py-1.5">
              <div className="flex items-center justify-between px-5 pt-2 pb-1">
                <p className="truncate text-caption font-medium text-muted-foreground" title={scope}>
                  {scope === "global" ? "All chats" : `Project · ${folderName(scope)}`}
                </p>
                {scope !== "global" ? (
                  <LinkButton onClick={() => forget(scope)}>Forget project</LinkButton>
                ) : null}
              </div>
              {groups.get(scope)!.map((entry) => (
                <MemoryRow key={entry.id} entry={entry} onError={setMemoryError} />
              ))}
            </div>
          ))
        )}
      </Card>

      <Card title="Allowed without asking">
        {settings.kodeAllowRules.length === 0 ? (
          <Empty title="No saved permissions">
            When Kode asks before running a command, choose "Always allow" to skip the question for that command in that
            project next time.
          </Empty>
        ) : (
          settings.kodeAllowRules.map((rule) => (
            <Row
              key={`${rule.root}\n${rule.tool}\n${rule.pattern}`}
              label={<code className="font-mono text-label">{rule.pattern}</code>}
              description={`${rule.tool === "run_command" ? "Command" : rule.tool} in ${folderName(rule.root)}`}
            >
              <PillButton tone="danger" onClick={() => removeAllowRule(rule)}>
                Remove
              </PillButton>
            </Row>
          ))
        )}
      </Card>
    </>
  );
}
