// Skills, laid out like Plugins: browse a collection or search all of
// skills.sh, and turn the installed ones on and off.

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { BookText, Check, ExternalLink, FileArchive, Folder, GitBranch, Loader2, MoreHorizontal, PenLine, Plus, Search, Trash2 } from "lucide-react";

import { InstallSkill, NewSkill, SkillDetails } from "@/components/settings/SkillDialogs";
import { openExternal, PillButton, Segmented, TextField } from "@/components/settings/settings-ui";
import { PublisherLogo } from "@/components/kode/Logo";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { Switch } from "@/components/ui/switch";
import { useSkills } from "@/hooks/use-skills";
import {
  analyzeSkill,
  commitSkillInstall,
  CURATED_REPOS,
  fetchGithubSkillFiles,
  fetchLocalSkill,
  fetchZipSkill,
  findSkillDir,
  forgetInstall,
  listRepoSkills,
  parseRepoRef,
  readInstalledRegistry,
  searchSkillsSh,
  type SkillAnalysis,
  type SkillBundle,
} from "@/lib/kode-marketplace";
import { ownerOf } from "@/lib/logos";
import { deleteUserSkill, getDisabledSkills, type KodeSkill, setSkillDisabled } from "@/lib/kode-skills";
import { useKodeWorkspace } from "@/lib/kode-workspace";
import { confirm } from "@/lib/confirm";
import { cn } from "@/lib/utils";

/** A skill that can be installed, from a repository or a search. */
type Offer = { key: string; name: string; description?: string; from: string; detail?: string; load: () => Promise<SkillBundle> };

const errorText = (error: unknown) => (error instanceof Error ? error.message : String(error));

const count = (n: number) => new Intl.NumberFormat(undefined, { notation: "compact", maximumFractionDigits: 1 }).format(n);

const repoName = (repo: { owner: string; repo: string }) => `${repo.owner}/${repo.repo}`;

/** What each repository holds, kept while the app runs. */
const opened = new Map<string, Offer[]>();

async function offersIn(source: string): Promise<Offer[]> {
  const known = opened.get(source);
  if (known) return known;
  const ref = parseRepoRef(source);
  if (!ref) throw new Error("Enter a GitHub repository, like owner/repo.");
  const found = (await listRepoSkills(ref.owner, ref.repo)).map((skill) => ({
    key: `${source}:${skill.path}`,
    name: skill.name,
    description: skill.description,
    from: ref.owner,
    detail: skill.license,
    load: () => fetchGithubSkillFiles(ref.owner, ref.repo, skill.path),
  }));
  opened.set(source, found);
  return found;
}

export function SkillsSection() {
  const { projects, chats, activeChatId, draftProjectId } = useKodeWorkspace();
  const projectRoot = useMemo(() => {
    const id = (activeChatId ? chats.find((chat) => chat.id === activeChatId)?.projectId : draftProjectId) ?? null;
    return projects.find((project) => project.id === id)?.path ?? null;
  }, [projects, chats, activeChatId, draftProjectId]);
  const { skills, reload, loading: loadingInstalled } = useSkills(projectRoot);

  const [show, setShow] = useState<"all" | "installed">("all");
  const [source, setSource] = useState(repoName(CURATED_REPOS[0]));
  const [offers, setOffers] = useState<Offer[] | null>(opened.get(source) ?? null);
  const [query, setQuery] = useState("");
  const [asking, setAsking] = useState(false);
  const [repoInput, setRepoInput] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [pending, setPending] = useState<{ bundle: SkillBundle; analysis: SkillAnalysis } | null>(null);
  const [reading, setReading] = useState<KodeSkill | null>(null);
  const [writing, setWriting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [disabled, setDisabled] = useState(() => new Set(getDisabledSkills()));
  const asked = useRef(0);

  const needle = query.trim();
  const searching = show === "all" && needle.length >= 2;

  // The open collection, or all of skills.sh once something is typed.
  useEffect(() => {
    if (show !== "all") return;
    const id = ++asked.current;
    const current = () => id === asked.current;
    setError(null);
    setOffers(searching ? null : (opened.get(source) ?? null));
    const load = async () => {
      try {
        const found = searching
          ? (await searchSkillsSh(needle)).map((skill): Offer => {
              const ref = parseRepoRef(skill.source);
              return {
                key: skill.id,
                name: skill.name,
                from: skill.source,
                detail: `${count(skill.installs)} installs`,
                load: async () => {
                  if (!ref) throw new Error("That skill isn't on GitHub.");
                  return fetchGithubSkillFiles(ref.owner, ref.repo, await findSkillDir(ref.owner, ref.repo, skill.skillId));
                },
              };
            })
          : await offersIn(source);
        if (current()) setOffers(found);
      } catch (caught) {
        if (!current()) return;
        setOffers([]);
        setError(errorText(caught));
      }
    };
    const timer = window.setTimeout(() => void load(), searching ? 300 : 0);
    return () => window.clearTimeout(timer);
  }, [show, source, needle, searching]);

  const inspect = useCallback(async (key: string, load: () => Promise<SkillBundle>) => {
    setBusy(key);
    setError(null);
    try {
      const bundle = await load();
      setPending({ bundle, analysis: analyzeSkill(bundle) });
    } catch (caught) {
      if (errorText(caught) !== "Import cancelled") setError(errorText(caught));
    } finally {
      setBusy(null);
    }
  }, []);

  const openRepo = () => {
    const ref = parseRepoRef(repoInput);
    if (!ref) return setError("Enter a GitHub repository, like owner/repo.");
    setAsking(false);
    setRepoInput("");
    setQuery("");
    setShow("all");
    setSource(repoName(ref));
    const { skill } = ref;
    if (skill) void inspect(skill, async () => fetchGithubSkillFiles(ref.owner, ref.repo, await findSkillDir(ref.owner, ref.repo, skill)));
  };

  const install = async () => {
    if (!pending) return;
    setBusy("install");
    setError(null);
    try {
      await commitSkillInstall(pending.bundle);
      setPending(null);
      await reload();
    } catch (caught) {
      setError(errorText(caught));
    } finally {
      setBusy(null);
    }
  };

  const toggle = (name: string, on: boolean) => {
    setSkillDisabled(name, !on);
    setDisabled((current) => {
      const next = new Set(current);
      if (on) next.delete(name);
      else next.add(name);
      return next;
    });
  };

  const remove = async (skill: KodeSkill) => {
    if (!(await confirm({ title: `Delete ${skill.name}?`, body: "Its folder is removed from this computer.", action: "Delete", danger: true }))) return;
    try {
      await deleteUserSkill(skill.dir);
      forgetInstall(skill.name);
      await reload();
    } catch (caught) {
      setError(errorText(caught));
    }
  };

  const names = useMemo(() => new Set(skills.map((skill) => skill.name)), [skills]);
  const registry = readInstalledRegistry();
  const installed = needle ? skills.filter((skill) => `${skill.name} ${skill.description}`.toLowerCase().includes(needle.toLowerCase())) : skills;
  const collections = CURATED_REPOS.some((repo) => repoName(repo) === source) ? CURATED_REPOS : [...CURATED_REPOS, { ...(parseRepoRef(source) ?? { owner: source, repo: "" }), label: source }];

  return (
    <div>
      <div className="flex flex-wrap items-center gap-2">
        <Segmented<"all" | "installed">
          value={show}
          options={[
            { value: "all", label: "All" },
            { value: "installed", label: skills.length ? `Installed ${skills.length}` : "Installed" },
          ]}
          onChange={setShow}
        />
        <div className="flex h-8 min-w-48 flex-1 items-center gap-2.5 rounded-lg border border-edge-strong px-3 focus-within:border-ring">
          <Search size={13} strokeWidth={1.7} className="shrink-0 text-muted-foreground" />
          <input value={query} onChange={(event) => setQuery(event.target.value)} placeholder="Search skills" aria-label="Search skills" spellCheck={false} className="min-w-0 flex-1 bg-transparent text-body outline-none placeholder:text-faint" />
          {searching ? (
            <button type="button" onClick={() => openExternal(`https://skills.sh/?q=${encodeURIComponent(needle)}`)} className="flex shrink-0 items-center gap-1 text-label text-muted-foreground hover:text-foreground">
              skills.sh <ExternalLink size={11} />
            </button>
          ) : null}
        </div>
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <button type="button" className="btn-primary flex h-7 items-center gap-1.5 rounded-lg px-3 text-label font-medium">
              {busy && busy !== "install" ? <Loader2 size={13} className="animate-spin" /> : <Plus size={13} />} Add skill
            </button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" className="w-52">
            <DropdownMenuItem onClick={() => setWriting(true)}>
              <PenLine size={13} /> Write one
            </DropdownMenuItem>
            <DropdownMenuItem onClick={() => setAsking(true)}>
              <GitBranch size={13} /> From GitHub
            </DropdownMenuItem>
            <DropdownMenuSeparator />
            <DropdownMenuItem onClick={() => void inspect("folder", fetchLocalSkill)}>
              <Folder size={13} /> From a folder
            </DropdownMenuItem>
            <DropdownMenuItem onClick={() => void inspect("zip", fetchZipSkill)}>
              <FileArchive size={13} /> From a ZIP file
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
      </div>

      {asking ? (
        <form
          className="mt-3 flex items-center gap-2"
          onSubmit={(event) => {
            event.preventDefault();
            openRepo();
          }}
        >
          <TextField value={repoInput} onChange={setRepoInput} placeholder="GitHub owner/repo, or a link" className="min-w-0 flex-1" autoFocus />
          <PillButton onClick={() => setAsking(false)}>Cancel</PillButton>
          <PillButton disabled={!repoInput.trim()} onClick={openRepo}>
            Open
          </PillButton>
        </form>
      ) : null}

      {show === "all" && !searching ? (
        <div className="mt-4 flex flex-wrap items-center gap-1">
          {collections.map((repo) => {
            const name = repoName(repo);
            return (
              <button key={name} type="button" title={name} aria-pressed={name === source} onClick={() => setSource(name)} className={cn("h-7 rounded-lg px-2.5 text-label transition-colors", name === source ? "bg-selected text-foreground" : "text-muted-foreground row-hover hover:text-foreground")}>
                {repo.label.replace(/ (Agent )?Skills$/, "")}
              </button>
            );
          })}
        </div>
      ) : null}

      {error && !pending ? <p className="mt-4 text-label text-danger">{error}</p> : null}

      {show === "installed" ? (
        installed.length === 0 ? (
          loadingInstalled ? null : <p className="py-20 text-center text-body text-muted-foreground">{needle ? "No installed skills match." : "Skills you install or write show here."}</p>
        ) : (
          <div className="settings-card mt-5">
            {installed.map((skill) => (
              <div key={`${skill.scope}:${skill.dir}`} className="flex items-center gap-3 px-4 py-3">
                <PublisherLogo owner={ownerOf(registry[skill.name]?.source)} icon={BookText} />
                <button type="button" onClick={() => setReading(skill)} className="min-w-0 flex-1 text-left">
                  <span className="flex items-baseline gap-2">
                    <span className="truncate text-body font-medium">{skill.name}</span>
                    <span className="shrink-0 text-label text-faint">{skill.scope === "project" ? "This project" : registry[skill.name]?.source}</span>
                  </span>
                  <span className="mt-0.5 block truncate text-label text-muted-foreground">{skill.description}</span>
                </button>
                <Switch checked={!disabled.has(skill.name)} onCheckedChange={(on) => toggle(skill.name, on)} />
                {skill.scope === "user" ? (
                  <DropdownMenu>
                    <DropdownMenuTrigger asChild>
                      <button type="button" aria-label={`More for ${skill.name}`} className="grid size-7 place-items-center rounded-lg text-faint row-hover hover:text-foreground">
                        <MoreHorizontal size={14} />
                      </button>
                    </DropdownMenuTrigger>
                    <DropdownMenuContent align="end">
                      <DropdownMenuItem variant="destructive" onClick={() => void remove(skill)}>
                        <Trash2 size={13} /> Delete
                      </DropdownMenuItem>
                    </DropdownMenuContent>
                  </DropdownMenu>
                ) : null}
              </div>
            ))}
          </div>
        )
      ) : offers === null ? (
        <div aria-busy="true" className="mt-5 grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-3">
          {Array.from({ length: 9 }, (_, index) => (
            <div key={index} className="h-[132px] animate-pulse rounded-xl border border-edge bg-card" />
          ))}
        </div>
      ) : (
        <div className="mt-5 grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-3">
          {offers.map((offer) => (
            <article key={offer.key} className="flex min-h-[132px] flex-col rounded-xl border border-edge bg-card p-4">
              <div className="flex items-start gap-3">
                <PublisherLogo owner={ownerOf(offer.from) ?? offer.from} icon={BookText} />
                <div className="min-w-0 flex-1">
                  <h3 className="truncate text-body font-semibold">{offer.name}</h3>
                  <p title={offer.description} className="mt-0.5 line-clamp-2 text-label leading-relaxed text-muted-foreground">
                    {offer.description ?? offer.from}
                  </p>
                </div>
              </div>
              <div className="mt-auto flex items-center justify-between gap-3 pt-3">
                <span className="tnum truncate text-label text-faint">{searching ? offer.detail : offer.from}</span>
                {names.has(offer.name) ? (
                  <span className="flex items-center gap-1 text-label text-success">
                    <Check size={12} /> Installed
                  </span>
                ) : (
                  <PillButton disabled={busy !== null} onClick={() => void inspect(offer.key, offer.load)}>
                    {busy === offer.key ? <Loader2 size={12} className="animate-spin" /> : null} Install
                  </PillButton>
                )}
              </div>
            </article>
          ))}
          {offers.length === 0 && !error ? <p className="col-span-full py-20 text-center text-body text-muted-foreground">No skills match.</p> : null}
        </div>
      )}

      {reading ? <SkillDetails skill={reading} projectRoot={projectRoot} onClose={() => setReading(null)} /> : null}
      {writing ? (
        <NewSkill
          onClose={() => setWriting(false)}
          onCreated={() => {
            setWriting(false);
            setShow("installed");
            void reload();
          }}
        />
      ) : null}
      {pending ? <InstallSkill {...pending} busy={busy === "install"} error={error} onInstall={() => void install()} onClose={() => { setPending(null); setError(null); }} /> : null}
    </div>
  );
}
