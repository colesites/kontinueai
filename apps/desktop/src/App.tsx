import { useAuth } from "@clerk/clerk-react";
import { useConvexAuth, useConvexConnectionState, useQuery } from "convex/react";
import { Loader2 } from "lucide-react";
import { useEffect, useState } from "react";
import { useStableUserId } from "@/hooks/use-stable-user-id";
import { ThemeProvider } from "@/components/theme/theme-provider";
import ViewLayout from "@/components/layout/view-layout";
import { AppRail } from "@/components/layout/AppRail";
import LeftSidebar from "@/components/layout/sidebar/LeftSidebar";
import { ImportDialog } from "@/components/import/ImportDialog";
import { GettingStarted } from "@/components/getting-started/GettingStarted";
import { StatusBar } from "@/components/layout/StatusBar";
import { WindowControls } from "@/components/layout/WindowControls";
import { SidebarProvider } from "@/components/ui/sidebar";
import { AuthProviders } from "@/components/auth/AuthProviders";
import { AuthScreen } from "@/components/auth/AuthScreen";
import { useUserSync } from "@/components/auth/UserSync";
import { useResolvedPlanTier } from "@/hooks/use-plan-tier";
import { api } from "@/lib/convex-api";
import { isAccountStartupReady } from "@/lib/startup-readiness";
import { KodeWorkspaceProvider, useKodeWorkspace } from "@/lib/kode-workspace";
import { openImport } from "@/lib/import-dialog";
import { useKeybinding } from "@/lib/kode-keybindings";
import { KodeAgentRuntimeProvider } from "@/lib/kode-agent-runtime";
import { SettingsView } from "@/components/settings/SettingsView";
import { ViewErrorBoundary } from "@/components/layout/ViewErrorBoundary";
import { TitleTooltips } from "@/components/ui/title-tooltips";

const STARTUP_TIMEOUT_MS = 15_000;
const OFFLINE_STARTUP_MS = 1_500;

function removeSplash() {
  const splash = document.getElementById("splash");
  if (splash && !splash.classList.contains("hide")) {
    splash.classList.add("hide");
    setTimeout(() => splash.remove(), 350);
  }
}

function StartupFailure({ signIn }: { signIn?: boolean }) {
  return (
    <main className="grid min-h-screen place-items-center bg-background p-6 text-foreground">
      <section role="alert" className="max-w-lg rounded-xl border border-edge bg-card p-6">
        <h1 className="text-lead font-semibold">
          {signIn ? "Couldn't connect to sign-in" : "Couldn't load your account"}
        </h1>
        <p className="mt-2 text-body text-muted-foreground">
          Check your internet connection and try again. If the problem persists, contact support@kontinueai.com.
        </p>
        <button
          className="btn-primary mt-5 h-8 rounded-lg px-3 text-body font-medium"
          onClick={() => window.location.reload()}
          type="button"
        >
          Retry startup
        </button>
      </section>
    </main>
  );
}

function StartupLoading() {
  return (
    <main className="fixed inset-0 z-50 grid place-items-center bg-chrome text-foreground" role="status">
      <span className="flex items-center gap-2.5 text-body text-muted-foreground">
        <Loader2 size={14} className="animate-spin" />
        Loading your account
      </span>
    </main>
  );
}

/** Keep the startup screen up until the saved account, sync, and usage plan agree. */
function SignedInStartup() {
  const { isAuthenticated } = useConvexAuth();
  const { isWebSocketConnected } = useConvexConnectionState();
  const plan = useResolvedPlanTier();
  // Never write a cached or transiently unauthenticated tier back to billing.
  const { synced, failed } = useUserSync(isWebSocketConnected ? plan : null);
  const usage = useQuery(api.kodeUsage.getUsage, isAuthenticated ? {} : "skip");
  const ready = isAccountStartupReady({
    isConvexAuthenticated: isAuthenticated,
    plan,
    usagePlan: usage?.plan,
    synced,
  });
  const [opened, setOpened] = useState(false);
  const [timedOut, setTimedOut] = useState(false);

  useEffect(() => {
    if (ready) {
      setOpened(true);
      removeSplash();
    }
  }, [ready]);

  useEffect(() => {
    if (opened) return;
    // No network at all: don't make the user wait out the full timeout.
    const wait = navigator.onLine ? STARTUP_TIMEOUT_MS : OFFLINE_STARTUP_MS;
    const timer = setTimeout(() => setTimedOut(true), wait);
    return () => clearTimeout(timer);
  }, [opened]);

  // Can't reach Convex: open the workspace offline instead of a dead end.
  // It shows the last known chats and plan, and local agents (Claude Code,
  // Codex, …) don't need the cloud. A sync that failed while connected is a
  // real error and still shows the failure screen.
  const offline = !isWebSocketConnected;
  useEffect(() => {
    if (!opened && timedOut && offline) {
      setOpened(true);
      removeSplash();
    }
  }, [opened, timedOut, offline]);

  const showFailure = !opened && !ready && ((timedOut && !offline) || failed);
  useEffect(() => {
    if (showFailure) removeSplash();
  }, [showFailure]);

  if (showFailure) return <StartupFailure />;
  if (!opened && !ready) return <StartupLoading />;
  return <WorkspaceContent signedIn />;
}

function WorkspaceContent({ signedIn }: { signedIn: boolean }) {
  const { activeTab, isSettingsOpen, settingsTab, closeSettings, openSettings } = useKodeWorkspace();
  useKeybinding("app.settings", () => {
    if (isSettingsOpen) closeSettings();
    else openSettings();
  });
  useKeybinding("kode.importSession", () => openImport(activeTab === "home" ? "link" : "computer"));

  // Workspaces and Chat have a sidebar; every other screen takes its place.
  const hasSidebar = (activeTab === "kode" || activeTab === "home") && !isSettingsOpen;

  return (
    <SidebarProvider>
      <div className="relative flex h-screen w-full flex-col overflow-hidden bg-chrome text-foreground">
        <div className="relative flex min-h-0 flex-1">
          <AppRail />
          <div className="relative flex min-w-0 flex-1">
            <div inert={isSettingsOpen} className="flex min-w-0 flex-1">
              {activeTab === "kode" || activeTab === "home" ? <LeftSidebar /> : null}
              <main className="flex min-w-0 flex-1 flex-col">
                <ViewLayout />
              </main>
            </div>
            {/* Over the screen you were on, which keeps running underneath. */}
            {isSettingsOpen ? (
              <ViewErrorBoundary name="settings" resetKey={String(settingsTab ?? "")}>
                <SettingsView onBack={closeSettings} initialTab={settingsTab} />
              </ViewErrorBoundary>
            ) : null}
          </div>
        </div>
        <StatusBar />
        <WindowControls hasSidebar={hasSidebar} />
        <GettingStarted />
        {signedIn ? <ImportDialog /> : null}
        {!signedIn && <AuthScreen />}
      </div>
    </SidebarProvider>
  );
}

function StartupGate() {
  const { isLoaded, isSignedIn } = useAuth();
  // Do not unmount the workspace during an auth refresh.
  const currentUser = useStableUserId();
  const [timedOut, setTimedOut] = useState(false);

  useEffect(() => {
    if (isLoaded) return;
    const timer = setTimeout(() => setTimedOut(true), STARTUP_TIMEOUT_MS);
    return () => clearTimeout(timer);
  }, [isLoaded]);

  useEffect(() => {
    if ((isLoaded && !isSignedIn) || (!isLoaded && timedOut)) removeSplash();
  }, [isLoaded, isSignedIn, timedOut]);

  if (currentUser) return <SignedInStartup key={currentUser} />;
  if (!isLoaded) return timedOut ? <StartupFailure signIn /> : <StartupLoading />;
  return <WorkspaceContent signedIn={false} />;
}

function MainApp() {
  return (
    <ThemeProvider defaultTheme="dark" storageKey="vite-ui-theme">
      <AuthProviders>
        <KodeWorkspaceProvider>
          <KodeAgentRuntimeProvider>
            <StartupGate />
            <TitleTooltips />
          </KodeAgentRuntimeProvider>
        </KodeWorkspaceProvider>
      </AuthProviders>
    </ThemeProvider>
  );
}

export default function App() {
  return <MainApp />;
}
