// Automations, Webhooks: secret links that start a thread when something
// happens elsewhere (GitHub and GitLab events, CI failures, alerts, any POST).

import { withoutWorktrees } from "@/lib/kode-worktree-home";
import { useMutation, useQuery } from "convex/react";
import { Check, ChevronRight, Copy, Eye, EyeOff, MoreHorizontal, Plus, RotateCw, Trash2 } from "lucide-react";
import { useState, type ReactNode } from "react";

import { Card, PillButton, Row, Select, TextField } from "@/components/settings/settings-ui";
import { Dialog, DialogBody, DialogContent, DialogFooter, fieldClassName } from "@/components/ui/dialog";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { Switch } from "@/components/ui/switch";
import { webhooksApi, type KodeWebhook, type KodeWebhookFilters, type KodeWebhookKind } from "@/lib/convex-api";
import { formatActivity } from "@/lib/kode-import";
import { webhookUrl } from "@/lib/kode-webhooks";
import { useKodeWorkspace } from "@/lib/kode-workspace";
import { cn } from "@/lib/utils";

const CONVEX_URL = import.meta.env.VITE_CONVEX_URL as string | undefined;

const KINDS: { id: KodeWebhookKind; label: string; hint: string }[] = [
  { id: "ci", label: "CI failures", hint: "Failed GitHub workflow runs or checks, failed GitLab pipelines" },
  { id: "pull_request", label: "Pull requests", hint: "Opened, reopened, ready for review or updated" },
  { id: "review", label: "Changes requested", hint: "A review that asks for changes" },
  { id: "issue", label: "Issues", hint: "Opened, reopened or labeled" },
  { id: "comment", label: "Comments", hint: "New comments on issues and pull requests" },
  { id: "push", label: "Pushes", hint: "Commits pushed to a branch" },
  { id: "other", label: "Other events", hint: "Anything else, including services that aren't GitHub or GitLab" },
];

const splitList = (text: string) =>
  text
    .split(/[\s,]+/)
    .map((item) => item.trim())
    .filter(Boolean);

const iconButton = "grid size-7 shrink-0 place-items-center rounded-lg text-faint row-hover hover:text-foreground";

export function WebhooksSection() {
  const hooks = useQuery(webhooksApi.kodeWebhooks.listWebhooks, {});
  const [adding, setAdding] = useState(false);
  return (
    <>
      <Card
        title="Webhooks"
        action={
          <button type="button" onClick={() => setAdding(true)} className="btn-primary flex h-7 items-center gap-1.5 rounded-lg px-2.5 text-label font-medium">
            <Plus size={13} /> New webhook
          </button>
        }
      >
        {hooks === undefined ? <p className="px-5 py-4 text-body text-muted-foreground">Loading</p> : null}
        {hooks?.length === 0 ? <p className="px-5 py-4 text-body text-muted-foreground">None yet. A webhook is a link that starts a thread when GitHub, GitLab, your CI or anything else calls it.</p> : null}
        {hooks?.map((hook) => <WebhookRow key={hook.id} hook={hook} />)}
      </Card>
      {adding ? <NewWebhook onClose={() => setAdding(false)} /> : null}
    </>
  );
}

function NewWebhook({ onClose }: { onClose: () => void }) {
  const create = useMutation(webhooksApi.kodeWebhooks.createWebhook);
  const { folders } = useKodeWorkspace();
  const [name, setName] = useState("");
  const [folderPath, setFolderPath] = useState("");
  const [instructions, setInstructions] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const add = async () => {
    setBusy(true);
    setError(null);
    try {
      const folder = folders.find((item) => item.path === folderPath);
      await create({ name: name.trim() || "Webhook", projectPath: folder?.path, projectName: folder?.name, instructions: instructions.trim() || undefined });
      onClose();
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : String(caught));
      setBusy(false);
    }
  };

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent title="New webhook" size="lg">
        <form
          className="contents"
          onSubmit={(event) => {
            event.preventDefault();
            void add();
          }}
        >
          <DialogBody className="space-y-4">
            <label className="block">
              <span className="mb-1.5 block text-label font-medium">Name</span>
              <input value={name} onChange={(event) => setName(event.target.value)} placeholder="CI failures" className={fieldClassName("h-9")} />
            </label>
            <div>
              <span className="mb-1.5 block text-label font-medium">Project</span>
              <Select value={folderPath} options={[{ value: "", label: "No project" }, ...withoutWorktrees(folders).map((folder) => ({ value: folder.path, label: folder.name }))]} onChange={setFolderPath} minWidth={220} />
            </div>
            <label className="block">
              <span className="mb-1.5 block text-label font-medium">What to do</span>
              <textarea value={instructions} onChange={(event) => setInstructions(event.target.value)} rows={3} placeholder="Fix the failing test and open a pull request" className={fieldClassName("resize-none py-2")} />
            </label>
            {error ? <p className="text-label text-danger">{error}</p> : null}
          </DialogBody>
          <DialogFooter>
            <button type="button" onClick={onClose} className="btn-quiet h-8 rounded-lg px-3 text-label font-medium">
              Cancel
            </button>
            <button type="submit" disabled={busy} className="btn-primary h-8 rounded-lg px-3 text-label font-medium disabled:opacity-60">
              Create
            </button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

/** A value to paste into GitHub or GitLab, with a copy button. */
function CopyField({ value, shown = value, children }: { value: string; shown?: string; children?: ReactNode }) {
  const [copied, setCopied] = useState(false);
  return (
    <span className="flex w-[340px] items-center rounded-lg border border-edge-strong bg-pane pl-3">
      <span className="min-w-0 flex-1 truncate font-mono text-label text-muted-foreground">{shown}</span>
      {children}
      <button
        type="button"
        aria-label="Copy"
        title="Copy"
        onClick={() =>
          void navigator.clipboard.writeText(value).then(() => {
            setCopied(true);
            window.setTimeout(() => setCopied(false), 1500);
          })
        }
        className={iconButton}
      >
        {copied ? <Check size={13} /> : <Copy size={13} />}
      </button>
    </span>
  );
}

function WebhookRow({ hook }: { hook: KodeWebhook }) {
  const update = useMutation(webhooksApi.kodeWebhooks.updateWebhook);
  const remove = useMutation(webhooksApi.kodeWebhooks.deleteWebhook);
  const [open, setOpen] = useState(!hook.lastEventAt);
  const [shown, setShown] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [branches, setBranches] = useState(hook.filters.branches.join(", "));
  const [authors, setAuthors] = useState(hook.filters.authors.join(", "));
  const kinds = hook.filters.kinds;
  const save = (filters: Partial<KodeWebhookFilters>) => void update({ id: hook.id, filters: { ...hook.filters, ...filters } });
  const reacts = kinds.length ? KINDS.filter((kind) => kinds.includes(kind.id)).map((kind) => kind.label).join(", ") : "Any event";

  return (
    <div>
      <div className="flex items-center gap-3 px-5 py-3">
        <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="flex min-w-0 flex-1 items-center gap-3 text-left">
          <ChevronRight size={13} className={cn("shrink-0 text-faint transition-transform", open && "rotate-90")} />
          <span className="min-w-0">
            <span className="block truncate text-body font-medium">{hook.name}</span>
            <span className="block truncate text-label text-muted-foreground">
              {hook.projectName ?? "No project"}, {hook.lastEventAt ? `last called ${formatActivity(hook.lastEventAt)}` : "not called yet"}
            </span>
          </span>
        </button>
        <Switch checked={hook.enabled} onCheckedChange={(enabled) => void update({ id: hook.id, enabled })} aria-label={`Use ${hook.name}`} />
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <button type="button" aria-label={`More for ${hook.name}`} className={iconButton}>
              <MoreHorizontal size={14} />
            </button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" className="w-52">
            <DropdownMenuItem title="The old link stops working" onClick={() => void update({ id: hook.id, rotateToken: true })}>
              <RotateCw size={13} /> Make a new link
            </DropdownMenuItem>
            {hook.signingSecret ? (
              <DropdownMenuItem title="Change it in GitHub or GitLab too" onClick={() => void update({ id: hook.id, rotateSecret: true })}>
                <RotateCw size={13} /> Make a new secret
              </DropdownMenuItem>
            ) : null}
            <DropdownMenuSeparator />
            <DropdownMenuItem variant="destructive" onClick={() => setDeleting(true)}>
              <Trash2 size={13} /> Delete
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
      </div>

      {open ? (
        <div className="mx-5 mb-4 divide-y divide-edge rounded-xl border border-edge">
          {hook.instructions ? <p className="px-3.5 py-3 text-body text-muted-foreground">{hook.instructions}</p> : null}
          <Row className="px-3.5" label="Link" description="The payload URL, sent as JSON">
            <CopyField value={webhookUrl(CONVEX_URL, hook.token)} />
          </Row>
          {hook.signingSecret ? (
            <Row className="px-3.5" label="Secret" description="GitHub's Secret, GitLab's Secret token">
              <CopyField value={hook.signingSecret} shown={shown ? hook.signingSecret : "•".repeat(32)}>
                <button type="button" onClick={() => setShown(!shown)} aria-label={shown ? "Hide secret" : "Show secret"} title={shown ? "Hide" : "Show"} className={iconButton}>
                  {shown ? <EyeOff size={13} /> : <Eye size={13} />}
                </button>
              </CopyField>
            </Row>
          ) : null}
          <Row className="px-3.5" label="Only accept signed calls" description={hook.requireSignature ? undefined : <span className="text-caution">Anyone with the link can start a thread.</span>}>
            <Switch checked={hook.requireSignature} onCheckedChange={(requireSignature) => void update({ id: hook.id, requireSignature })} aria-label="Only accept signed calls" />
          </Row>
          <Row className="px-3.5" label="Reacts to">
            <DropdownMenu>
              <DropdownMenuTrigger asChild>
                <button type="button" className="btn-quiet flex h-8 max-w-[340px] items-center gap-2 rounded-lg px-3 text-label">
                  <span className="truncate">{reacts}</span>
                </button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end" className="w-64">
                {KINDS.map((kind) => (
                  <DropdownMenuItem
                    key={kind.id}
                    title={kind.hint}
                    // Stays open: more than one can be picked.
                    onSelect={(event) => {
                      event.preventDefault();
                      save({ kinds: kinds.includes(kind.id) ? kinds.filter((id) => id !== kind.id) : [...kinds, kind.id] });
                    }}
                  >
                    <span className="flex-1">{kind.label}</span>
                    {kinds.includes(kind.id) ? <Check size={13} /> : null}
                  </DropdownMenuItem>
                ))}
              </DropdownMenuContent>
            </DropdownMenu>
          </Row>
          <Row className="px-3.5" label="On branches" description="Separate them with commas, like main, release/*">
            <span onBlur={() => save({ branches: splitList(branches) })}>
              <TextField value={branches} onChange={setBranches} placeholder="Any" className="w-52" />
            </span>
          </Row>
          <Row className="px-3.5" label="From people" description="Set this for public repositories, where anyone can open an issue">
            <span onBlur={() => save({ authors: splitList(authors) })}>
              <TextField value={authors} onChange={setAuthors} placeholder="Anyone" className="w-52" />
            </span>
          </Row>
        </div>
      ) : null}

      <Dialog open={deleting} onOpenChange={setDeleting}>
        <DialogContent title={`Delete ${hook.name}?`} description="Its link stops working right away.">
          <DialogFooter className="pt-4">
            <PillButton onClick={() => setDeleting(false)}>Cancel</PillButton>
            <PillButton tone="danger" onClick={() => void remove({ id: hook.id })}>
              Delete
            </PillButton>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  );
}
