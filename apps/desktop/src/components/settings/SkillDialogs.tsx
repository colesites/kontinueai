// The skill screens that open over the list: read a skill, write a new one,
// and check one from the internet before it goes on disk.

import { useEffect, useState } from "react";
import { ChevronRight, Loader2, TriangleAlert } from "lucide-react";

import { PillButton } from "@/components/settings/settings-ui";
import { Dialog, DialogBody, DialogContent, DialogFooter, fieldClassName } from "@/components/ui/dialog";
import type { SkillAnalysis, SkillBundle } from "@/lib/kode-marketplace";
import { createUserSkill, type KodeSkill, listSkillFiles, readSkillFile, type SkillFile } from "@/lib/kode-skills";
import { cn } from "@/lib/utils";

const message = (error: unknown) => (error instanceof Error ? error.message : String(error));

export function SkillDetails({ skill, projectRoot, onClose }: { skill: KodeSkill; projectRoot: string | null; onClose: () => void }) {
  const [files, setFiles] = useState<SkillFile[]>([]);
  const [open, setOpen] = useState<{ path: string; content: string } | null>(null);

  useEffect(() => {
    void listSkillFiles(skill, projectRoot)
      .then((list) => setFiles(list.filter((file) => !file.is_dir && file.path !== "SKILL.md")))
      .catch(() => setFiles([]));
  }, [skill, projectRoot]);

  const show = async (path: string) => {
    if (open?.path === path) return setOpen(null);
    const content = await readSkillFile(skill, projectRoot, path).catch((error: unknown) => `Couldn't read ${path}: ${message(error)}`);
    setOpen({ path, content });
  };

  return (
    <Dialog open onOpenChange={(next) => !next && onClose()}>
      <DialogContent title={skill.name} description={skill.description} size="lg" className="max-h-[80vh]">
        <DialogBody className="space-y-4">
          <pre className="font-sans text-body leading-relaxed whitespace-pre-wrap text-muted-foreground">{skill.body}</pre>
          {files.length ? (
            <ul className="divide-y divide-edge rounded-xl border border-edge">
              {files.map((file) => (
                <li key={file.path}>
                  <button type="button" aria-expanded={open?.path === file.path} onClick={() => void show(file.path)} className="flex h-9 w-full items-center gap-2 px-3 text-left font-mono text-label">
                    <ChevronRight size={12} className={cn("shrink-0 text-faint transition-transform", open?.path === file.path && "rotate-90")} />
                    <span className="truncate">{file.path}</span>
                  </button>
                  {open?.path === file.path ? <pre className="max-h-64 overflow-auto border-t border-edge px-3 py-2.5 font-mono text-caption whitespace-pre-wrap text-muted-foreground">{open.content}</pre> : null}
                </li>
              ))}
            </ul>
          ) : null}
        </DialogBody>
      </DialogContent>
    </Dialog>
  );
}

export function NewSkill({ onClose, onCreated }: { onClose: () => void; onCreated: () => void }) {
  const [draft, setDraft] = useState({ name: "", description: "", body: "" });
  const [error, setError] = useState<string | null>(null);
  const ready = draft.name.trim() && draft.description.trim() && draft.body.trim();

  const create = async () => {
    // Typed as words, saved the way skill folders are named.
    const name = draft.name.trim().toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "");
    if (!name) return setError("The name needs at least one letter or number.");
    try {
      await createUserSkill({ name, description: draft.description, body: draft.body });
      onCreated();
    } catch (caught) {
      setError(message(caught));
    }
  };

  return (
    <Dialog open onOpenChange={(next) => !next && onClose()}>
      <DialogContent title="New skill" size="lg">
        <form
          className="contents"
          onSubmit={(event) => {
            event.preventDefault();
            void create();
          }}
        >
          <DialogBody className="space-y-4">
            <label className="block">
              <span className="mb-1.5 block text-label font-medium">Name</span>
              <input value={draft.name} onChange={(event) => setDraft({ ...draft, name: event.target.value })} placeholder="release-notes" className={fieldClassName("h-9")} />
            </label>
            <label className="block">
              <span className="mb-1.5 block text-label font-medium">When agents should use it</span>
              <input value={draft.description} onChange={(event) => setDraft({ ...draft, description: event.target.value })} placeholder="Writing the notes for a new version" className={fieldClassName("h-9")} />
            </label>
            <label className="block">
              <span className="mb-1.5 block text-label font-medium">Instructions</span>
              <textarea value={draft.body} onChange={(event) => setDraft({ ...draft, body: event.target.value })} rows={9} className={fieldClassName("resize-y py-2.5 leading-relaxed")} />
            </label>
            {error ? <p className="text-label text-danger">{error}</p> : null}
          </DialogBody>
          <DialogFooter>
            <PillButton onClick={onClose}>Cancel</PillButton>
            <button type="submit" disabled={!ready} className="btn-primary h-7 rounded-lg px-3 text-label font-medium disabled:opacity-50">
              Create
            </button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

/** Nothing is written until the person has seen what the skill brings. */
export function InstallSkill({ bundle, analysis, busy, error, onInstall, onClose }: { bundle: SkillBundle; analysis: SkillAnalysis; busy: boolean; error: string | null; onInstall: () => void; onClose: () => void }) {
  const facts = [bundle.source, `${analysis.fileCount} file${analysis.fileCount === 1 ? "" : "s"}`, analysis.license].filter(Boolean).join(", ");
  return (
    <Dialog open onOpenChange={(next) => !next && onClose()}>
      <DialogContent title={`Install ${bundle.name}`} description={facts}>
        <DialogBody className="space-y-4">
          {analysis.description ? <p className="text-body leading-relaxed">{analysis.description}</p> : null}
          {analysis.scripts.length ? (
            <div>
              <p className="flex items-center gap-2 text-body text-caution">
                <TriangleAlert size={14} /> It includes scripts an agent can run
              </p>
              <ul className="mt-2 space-y-1 font-mono text-label text-muted-foreground">
                {analysis.scripts.slice(0, 8).map((script) => (
                  <li key={script} className="truncate">
                    {script}
                  </li>
                ))}
                {analysis.scripts.length > 8 ? <li className="font-sans">and {analysis.scripts.length - 8} more</li> : null}
              </ul>
            </div>
          ) : null}
          {error ? <p className="text-label text-danger">{error}</p> : null}
        </DialogBody>
        <DialogFooter>
          <PillButton onClick={onClose}>Cancel</PillButton>
          <PillButton tone="primary" disabled={busy} onClick={onInstall}>
            {busy ? <Loader2 size={12} className="animate-spin" /> : null} Install
          </PillButton>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
