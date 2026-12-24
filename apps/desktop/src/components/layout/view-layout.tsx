import type { ReactNode } from "react";
import { type KodeTab, useKodeWorkspace } from "@/lib/kode-workspace";
import HomeView from "@/components/view/HomeView";
import CanvasView from "@/components/view/CanvasView";
import TasksView from "@/components/view/TasksView";
import AssistantView from "@/components/view/AssistantView";
import AutomationsView from "@/components/view/AutomationsView";
import DesignView from "@/components/view/DesignView";
import KodeView from "@/components/view/KodeView";
import NotificationsView from "@/components/view/NotificationsView";
import PluginsView from "@/components/view/PluginsView";
import { useImportSyncDeps } from "@/components/kode/ImportedChatBar";
import { useImportBackgroundSync } from "@/lib/kode-import-sync";
import { useOrchestrationBridge } from "@/lib/kode-orchestration";
import { useContinuitySync } from "@/lib/kode-continuity";
import { useImportContextUpload } from "@/lib/kode-import-cloud";
import { useWebhookThreads } from "@/lib/kode-webhooks";
import { KodeRemoteHost } from "@/lib/kode-remote-host";
import { threadsOnScreen, usePanes } from "@/lib/kode-panes";
import { usePrWatcher } from "@/lib/kode-pr-watcher";
import { RunNotifications } from "./RunNotifications";
import { ViewErrorBoundary } from "./ViewErrorBoundary";
import { GlobalShortcuts } from "./GlobalShortcuts";
import { MenuBridge } from "./MenuBridge";
import { KodePersonalSync } from "@/lib/kode-personal-sync";
import { UpdateDialog } from "./UpdateDialog";
import { CommandPalette } from "./CommandPalette";
import { useTrackUnseen } from "@/lib/kode-attention";
import { useAutomationRunner } from "@/lib/kode-automations";
import { useAutoArchive } from "@/lib/kode-auto-archive";
import { useAutoReview } from "@/lib/kode-auto-review";
import { useAutoCleanup } from "@/lib/kode-cleanup";
import { useTaskReminders } from "@/lib/task-reminders";
import { BotDialogHost } from "@/components/kode/BotDialog";
import { ConfirmDialog } from "@/components/ui/confirm-dialog";
import { cn } from "@/lib/utils";

/** Screens without a sidebar: they fill the window beside the rail. */
const FULL_PAGES: Partial<Record<KodeTab, () => ReactNode>> = {
  notifications: NotificationsView,
  tasks: TasksView,
  automations: AutomationsView,
  plugins: PluginsView,
  design: DesignView,
  assistant: AssistantView,
  canvas: CanvasView,
};

const ViewLayout = () => {
  const { activeTab, kodeChats, activeChatId } = useKodeWorkspace();
  // Imported chats stay in sync even when they aren't open (or Kode isn't
  // the active tab), and other agents can reach Kode through its MCP server.
  useImportBackgroundSync(useImportSyncDeps());
  useOrchestrationBridge();
  // Agent sessions and scheduled prompts mirrored to Convex.
  useContinuitySync();
  // Imported chats' context follows you to your other devices.
  useImportContextUpload(kodeChats.map((chat) => chat.id));
  // Webhook events (GitHub, CI, …) start threads.
  useWebhookThreads();
  usePrWatcher();
  // Threads that finish while you are elsewhere stay marked until opened.
  const panes = usePanes();
  useTrackUnseen(activeTab === "kode" ? threadsOnScreen(panes) : []);
  useAutoArchive();
  useAutoReview();
  useAutomationRunner();
  useAutoCleanup();
  // Task reminders show as macOS notifications from any screen.
  useTaskReminders();

  const FullPage = FULL_PAGES[activeTab];

  return (
    <>
      {/* Kode stays mounted behind the other screens, so shells, pages and
          running threads carry on. Each pane catches its own crashes. */}
      <div className={cn("relative flex min-h-0 flex-1 flex-col", !FullPage && "overflow-hidden rounded-bl-xl border-b border-l border-edge bg-pane")}>
        <div inert={activeTab !== "kode"} className={cn("flex min-h-0 flex-1 flex-col", activeTab !== "kode" && "invisible absolute inset-0")}>
          <ViewErrorBoundary name="kode" resetKey="">
            <KodeView visible={activeTab === "kode"} />
          </ViewErrorBoundary>
        </div>
        {activeTab === "kode" ? null : (
          <ViewErrorBoundary name={activeTab} resetKey={`${activeTab}:${activeChatId ?? ""}`}>
            {FullPage ? (
              <>
                <div data-tauri-drag-region className="h-10 shrink-0" />
                <div className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-tl-xl border-t border-b border-l border-edge bg-pane">
                  <FullPage />
                </div>
              </>
            ) : (
              <HomeView />
            )}
          </ViewErrorBoundary>
        )}
      </div>
      <RunNotifications />
      {/* Your phone and the web app can run Kode here (Settings → Remote control). */}
      <KodeRemoteHost />
      <GlobalShortcuts />
      <MenuBridge />
      <KodePersonalSync />
      <UpdateDialog />
      <BotDialogHost />
      <ConfirmDialog />
      <CommandPalette />
    </>
  );
};

export default ViewLayout;
