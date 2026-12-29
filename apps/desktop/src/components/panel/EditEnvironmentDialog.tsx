import { useEffect, useState } from "react";
import { addWorktree } from "@/lib/kode-branches";
import { ChevronDown, Folder, GitBranch, Loader2, Plus, X } from "lucide-react";
import { BranchPicker } from "@/components/kode/BranchPicker";
import { useBranches } from "@/lib/git-branches";
import { getEnvironment, saveEnvironment, type EnvVariable } from "@/lib/kode-environments";
import { useKodeWorkspace } from "@/lib/kode-workspace";
import { Dialog, DialogBody, DialogContent, DialogFooter, fieldClassName } from "@/components/ui/dialog";
import { Switch } from "@/components/ui/switch";
import { cn } from "@/lib/utils";
import { ScopedSettingsPanel, type ScopeTarget } from "./ScopedSettingsPanel";
import { environmentSettings, loadProjectSettings, saveProjectSettings, type ScopedSettings } from "@/lib/kode-scoped-settings";
import { nameOf } from "@/lib/paths";

const NAME_RE = /^[A-Za-z_][A-Za-z0-9_]*$/;

/** Edit environment (like Claude Code): name, folder + branch/worktree, variables. */
export function EditEnvironmentDialog({
  projectName,
  projectPath,
  onClose,
}: {
  projectName: string | null;
  projectPath: string;
  onClose: () => void;
}) {
  const { newChat, ensureFolder } = useKodeWorkspace();
  const saved = getEnvironment(projectPath);
  const [name, setName] = useState(saved.name ?? projectName ?? "");
  const [variables, setVariables] = useState<EnvVariable[]>(saved.variables);
  const [worktree, setWorktree] = useState(false);
  const [worktreeBranch, setWorktreeBranch] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [setup, setSetup] = useState(saved.setup ?? "");
  const [scoped, setScoped] = useState<ScopedSettings>(() => environmentSettings(projectPath));
  const [scopeTarget, setScopeTarget] = useState<ScopeTarget>("environment");
  useEffect(() => {
    // Prefer showing the project file when it has settings and this Mac has none.
    if (Object.keys(environmentSettings(projectPath)).length > 0) return;
    void loadProjectSettings(projectPath).then((fromFile) => {
      if (Object.keys(fromFile).length > 0) {
        setScoped(fromFile);
        setScopeTarget("project");
      }
    });
  }, [projectPath]);
  const { branches, reload } = useBranches(projectPath);
  const folderName = nameOf(projectPath);

  const badName = variables.find((v) => v.name.trim() && !NAME_RE.test(v.name.trim()));

  const save = async () => {
    if (badName) {
      setError(`"${badName.name}" isn't a valid variable name. Use letters, digits and _.`);
      return;
    }
    setSaving(true);
    setError(null);
    try {
      const cleaned = variables.filter((v) => v.name.trim()).map((v) => ({ name: v.name.trim(), value: v.value }));
      if (scopeTarget === "project") await saveProjectSettings(projectPath, scoped);
      const env = { ...getEnvironment(projectPath), name: name.trim() || undefined, variables: cleaned, setup: setup.trim() || undefined, settings: scopeTarget === "environment" ? scoped : {} };
      saveEnvironment(projectPath, env);
      if (worktree) {
        if (!worktreeBranch.trim()) throw new Error("Enter a branch name for the worktree.");
        const path = await addWorktree(projectPath, worktreeBranch.trim());
        newChat(ensureFolder(path));
      }
      onClose();
    } catch (err) {
      setError(typeof err === "string" ? err : err instanceof Error ? err.message : "Couldn't save.");
    } finally {
      setSaving(false);
    }
  };

  const set = variables.filter((v) => v.name.trim()).length;
  const change = (index: number, next: Partial<EnvVariable>) => setVariables((list) => list.map((v, i) => (i === index ? { ...v, ...next } : v)));

  return (
    <Dialog open onOpenChange={(open) => !open && !saving && onClose()}>
      <DialogContent title="Environment" size="lg">
        <DialogBody className="space-y-5">
          <label className="block">
            <span className="mb-1.5 block text-label font-medium">Name</span>
            <input value={name} onChange={(e) => setName(e.target.value)} className={fieldClassName("h-9")} />
          </label>

          <div>
            <p className="mb-1.5 text-label font-medium">Folder</p>
            <div className="divide-y divide-edge rounded-xl border border-edge">
              <div className="flex h-11 items-center gap-2.5 pr-1.5 pl-3.5">
                <Folder size={14} strokeWidth={1.7} className="shrink-0 text-muted-foreground" />
                <span title={projectPath} className="min-w-0 flex-1 truncate text-body">
                  {folderName}
                </span>
                <BranchPicker root={projectPath} repoName={folderName} side="bottom" align="end" onChanged={() => void reload()}>
                  <button type="button" className="flex h-7 min-w-0 items-center gap-1.5 rounded-lg px-2 text-label text-muted-foreground row-hover hover:text-foreground">
                    <GitBranch size={12} strokeWidth={1.7} className="shrink-0" />
                    <span className="truncate">{branches?.current ?? "Branch"}</span>
                    <ChevronDown size={11} className="shrink-0" />
                  </button>
                </BranchPicker>
              </div>
              <label className="flex h-11 items-center gap-3 px-3.5">
                <span className="flex-1 text-body">Move to a new worktree</span>
                <Switch checked={worktree} onCheckedChange={setWorktree} />
              </label>
              {worktree ? (
                <div className="px-3.5 py-3">
                  <input value={worktreeBranch} onChange={(e) => setWorktreeBranch(e.target.value)} aria-label="Branch for the worktree" placeholder="Branch for the worktree" className={fieldClassName("h-8 text-label")} />
                </div>
              ) : null}
            </div>
          </div>

          <label className="block">
            <span className="mb-1.5 block text-label font-medium">Set up new worktrees</span>
            <input value={setup} onChange={(e) => setSetup(e.target.value)} placeholder="bun install" spellCheck={false} className={fieldClassName("h-8 font-mono text-label")} />
            <span className="mt-1.5 block text-label text-muted-foreground">
              Runs in each new worktree before its agent starts. <code className="font-mono">$KONTINUE_PROJECT</code> is this folder.
            </span>
          </label>

          <div>
            <div className="mb-1.5 flex items-center">
              <p className="flex-1 text-label font-medium">
                Variables {set ? <span className="tnum ml-1 font-normal text-faint">{set}</span> : null}
              </p>
              <button type="button" onClick={() => setVariables((list) => [...list, { name: "", value: "" }])} className="flex h-6 items-center gap-1 rounded-md px-1.5 text-label text-muted-foreground row-hover hover:text-foreground">
                <Plus size={12} /> Add
              </button>
            </div>
            {variables.length ? (
              <div className="space-y-1.5">
                {variables.map((variable, index) => (
                  <div key={index} className="flex items-center gap-1.5">
                    <input value={variable.name} onChange={(e) => change(index, { name: e.target.value })} aria-label="Name" placeholder="NAME" spellCheck={false} className={fieldClassName(cn("h-8 w-[40%] font-mono text-label", variable.name.trim() && !NAME_RE.test(variable.name.trim()) && "border-danger"))} />
                    <input value={variable.value} onChange={(e) => change(index, { value: e.target.value })} aria-label="Value" placeholder="value" spellCheck={false} className={fieldClassName("h-8 min-w-0 flex-1 font-mono text-label")} />
                    <button type="button" aria-label="Remove" onClick={() => setVariables((list) => list.filter((_, i) => i !== index))} className="grid size-7 shrink-0 place-items-center rounded-lg text-faint row-hover hover:text-foreground">
                      <X size={13} />
                    </button>
                  </div>
                ))}
              </div>
            ) : (
              <p className="text-label text-muted-foreground">Terminals and agents in this folder get these. They stay on this computer.</p>
            )}
          </div>

          <ScopedSettingsPanel value={scoped} onChange={setScoped} target={scopeTarget} onTargetChange={setScopeTarget} />
          {error ? <p className="text-label text-danger">{error}</p> : null}
        </DialogBody>
        <DialogFooter>
          <button type="button" onClick={onClose} disabled={saving} className="btn-quiet h-8 rounded-lg px-3 text-label font-medium">
            Cancel
          </button>
          <button type="button" onClick={() => void save()} disabled={saving} className="btn-primary flex h-8 items-center gap-1.5 rounded-lg px-3 text-label font-medium disabled:opacity-60">
            {saving ? <Loader2 size={13} className="animate-spin" /> : null}
            Save
          </button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
