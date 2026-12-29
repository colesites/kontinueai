// Getting started: what there is to set up and try. A step is done when the
// app can see it is; once done it stays done.

import { deviceStore } from "@/lib/device-store";
import { type LucideIcon, Bot, CalendarClock, FolderPlus, GitPullRequest, Globe, MessageSquarePlus, MonitorSmartphone, PenTool, Rows3, Wrench } from "lucide-react";
import { useEffect, useMemo, useSyncExternalStore } from "react";
import { useAppSettings } from "@/lib/app-settings";
import { useQueue } from "@/lib/kode-attention";
import { useAutomations } from "@/lib/kode-automations";
import { useCliStore } from "@/lib/kode-cli";
import { useDesigns } from "@/lib/kode-designs";
import { useAnySetup } from "@/lib/kode-environments";
import { usePrThreads } from "@/lib/kode-prs";
import { useKodeWorkspace } from "@/lib/kode-workspace";
import { thisComputer } from "@/lib/platform";

export type StepId = "agent" | "project" | "thread" | "phone" | "setup" | "parallel" | "browser" | "pr" | "automation" | "design";

export const STEPS: { id: StepId; group: "Set up" | "Try next"; title: string; text: string; action: string; icon: LucideIcon }[] = [
  { id: "agent", group: "Set up", title: "Connect an agent", text: `Use the Claude, ChatGPT or Cursor plan you already pay for. Kontinue runs the agent installed on ${thisComputer} with its own sign-in.`, action: "Choose agents", icon: Bot },
  { id: "project", group: "Set up", title: "Add a project", text: `Pick a folder on ${thisComputer}. Agents work in it, and every project keeps its own threads, files and terminals.`, action: "Add a folder", icon: FolderPlus },
  { id: "thread", group: "Set up", title: "Start a thread", text: "Say what you want built or fixed. The agent reads the code, makes the change and shows you the diff.", action: "New thread", icon: MessageSquarePlus },
  { id: "phone", group: "Set up", title: "Take it with you", text: `Follow threads, answer questions and send new work from your phone or the web while ${thisComputer} does the work.`, action: "Set up remote control", icon: MonitorSmartphone },
  { id: "setup", group: "Set up", title: "Set up new worktrees", text: "Save your install command once. It runs in every new worktree, so an agent there starts with everything in place.", action: "Open Environment", icon: Wrench },
  { id: "parallel", group: "Try next", title: "Run two threads at once", text: "Start a second thread while the first works. Give it its own worktree and they never touch the same files.", action: "New thread", icon: Rows3 },
  { id: "browser", group: "Try next", title: "Point at your app", text: "Open your app in the browser here, click what should change and write a note. The agent gets the element and a picture.", action: "Open the browser", icon: Globe },
  { id: "pr", group: "Try next", title: "Open a pull request", text: "Commit, push and open the pull request from Source control. Auto-fix can then keep its checks green.", action: "Open Workspaces", icon: GitPullRequest },
  { id: "automation", group: "Try next", title: "Schedule an automation", text: "Have an agent update dependencies every Monday, or read yesterday's commits before you start.", action: "Open Automations", icon: CalendarClock },
  { id: "design", group: "Try next", title: "Design a screen", text: "Describe a screen and edit it on a canvas. The coding agent gets the exact layout, colors and text.", action: "Open Design", icon: PenTool },
];

const KEY = "kontinue.getting-started";
let finished: ReadonlySet<StepId> = (() => {
  try {
    return new Set(JSON.parse(deviceStore.getItem(KEY) ?? "[]") as StepId[]);
  } catch {
    return new Set<StepId>();
  }
})();
const listeners = new Set<() => void>();
/** Steps the app saw happen. */
export function finish(ids: StepId[]) {
  if (ids.every((id) => finished.has(id))) return;
  finished = new Set([...finished, ...ids]);
  try {
    deviceStore.setItem(KEY, JSON.stringify([...finished]));
  } catch {
    // Kept for this session.
  }
  for (const listener of listeners) listener();
}

export function useGettingStarted() {
  const { kodeProviders, remoteControl } = useAppSettings();
  const { statuses } = useCliStore();
  const { folders, kodeChats } = useKodeWorkspace();
  const running = useQueue(kodeChats).filter((item) => item.attention === "working").length;
  const prs = Object.keys(usePrThreads()).length;
  const automations = useAutomations().length;
  const designs = useDesigns().length;
  const setup = useAnySetup();
  const agent = kodeProviders.some((provider) => provider.enabled && statuses?.some((status) => status.instance === provider.id && status.loggedIn !== false));

  const now = useMemo(() => {
    const done: Record<StepId, boolean> = {
      agent,
      project: folders.length > 0,
      thread: kodeChats.length > 0,
      phone: remoteControl,
      setup,
      parallel: running > 1,
      browser: false, // marked by the browser itself
      pr: prs > 0,
      automation: automations > 0,
      design: designs > 0,
    };
    return STEPS.filter((step) => done[step.id]).map((step) => step.id);
  }, [agent, folders.length, kodeChats.length, remoteControl, setup, running, prs, automations, designs]);
  useEffect(() => finish(now), [now]);

  const saved = useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    () => finished,
  );
  const done = STEPS.filter((step) => saved.has(step.id) || now.includes(step.id)).length;
  return { isDone: (id: StepId) => saved.has(id) || now.includes(id), done, total: STEPS.length };
}
