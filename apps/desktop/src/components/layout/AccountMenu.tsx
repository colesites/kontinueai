import { useClerk, useUser } from "@clerk/clerk-react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { relaunch } from "@tauri-apps/plugin-process";
import { ArrowUpRight, CircleHelp, Gauge, Keyboard, Laptop, ListChecks, LogOut, type LucideIcon, MessageSquareText, Moon, RefreshCw, RotateCw, ScrollText, Settings, Sun, UserCircle } from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuShortcut,
  DropdownMenuSub,
  DropdownMenuSubContent,
  DropdownMenuSubTrigger,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { useTheme } from "@/components/theme/theme-provider";
import { PLAN_LABEL } from "@/components/usage/KodeUsageCard";
import { useDisplayPlanTier } from "@/hooks/use-plan-tier";
import { useKodeAgentRuntime } from "@/lib/kode-agent-runtime";
import { keyLabel, useBindings } from "@/lib/kode-keybindings";
import { useKodeWorkspace } from "@/lib/kode-workspace";
import { openGettingStarted } from "@/lib/getting-started";
import { checkForUpdates } from "@/lib/updater";
import { cn } from "@/lib/utils";
import { railButton } from "./AppRail";

const THEMES = [
  { value: "system", label: "System", icon: Laptop },
  { value: "light", label: "Light", icon: Sun },
  { value: "dark", label: "Dark", icon: Moon },
] as const;

const LINKS: { label: string; url: string; icon: LucideIcon }[] = [
  { label: "Help", url: "https://kontinueai.com", icon: CircleHelp },
  { label: "What's new", url: "https://github.com/colesites/kontinueai/releases", icon: ScrollText },
  { label: "Send feedback", url: "mailto:support@kontinueai.com?subject=Kontinue%20AI%20desktop", icon: MessageSquareText },
];

/** The gear at the bottom of the rail: your account, settings and the app itself. */
export function AccountMenu() {
  const { signOut, openUserProfile } = useClerk();
  const { user } = useUser();
  const { openSettings, isSettingsOpen } = useKodeWorkspace();
  const { statusByChat } = useKodeAgentRuntime();
  const { plan, stale } = useDisplayPlanTier();
  const { theme, setTheme } = useTheme();
  const bindings = useBindings();

  const email = user?.primaryEmailAddress?.emailAddress ?? "";
  const name = user?.fullName || user?.firstName || email || "Account";
  const planName = plan === null ? "Loading plan" : `${PLAN_LABEL[plan]}${stale ? ", offline" : ""}`;
  const busy = Object.values(statusByChat).filter((status) => status !== "idle").length;

  const openProfile = () => {
    try {
      openUserProfile?.();
    } catch {
      openSettings("account");
    }
  };

  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <button
          type="button"
          title="Settings and account"
          data-tooltip-side="right"
          aria-label="Settings and account"
          className={cn(railButton, isSettingsOpen && "bg-selected text-foreground hover:bg-selected")}
        >
          <Settings size={16} strokeWidth={1.6} />
        </button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" side="right" sideOffset={6} className="w-56">
        <DropdownMenuItem onSelect={openProfile}>
          {user?.imageUrl ? <img src={user.imageUrl} alt="" className="size-5 rounded-full object-cover" /> : <UserCircle />}
          <span className="min-w-0 flex-1 truncate">{name}</span>
          <span className="shrink-0 text-caption text-faint">{planName}</span>
        </DropdownMenuItem>
        <DropdownMenuSeparator />
        <DropdownMenuItem onSelect={() => openSettings("general")}>
          <Settings />
          <span>Settings</span>
          <DropdownMenuShortcut>{keyLabel(bindings["app.settings"] ?? "")}</DropdownMenuShortcut>
        </DropdownMenuItem>
        <DropdownMenuItem onSelect={() => openSettings("usage")}>
          <Gauge />
          <span>Usage</span>
        </DropdownMenuItem>
        <DropdownMenuItem onSelect={() => openSettings("shortcuts")}>
          <Keyboard />
          <span>Keyboard shortcuts</span>
        </DropdownMenuItem>
        <DropdownMenuItem onSelect={openGettingStarted}>
          <ListChecks />
          <span>Getting started</span>
        </DropdownMenuItem>
        <DropdownMenuSub>
          <DropdownMenuSubTrigger>
            {theme === "dark" ? <Moon /> : theme === "light" ? <Sun /> : <Laptop />}
            <span>Theme</span>
          </DropdownMenuSubTrigger>
          <DropdownMenuSubContent sideOffset={6} alignOffset={-4}>
            {THEMES.map(({ value, label, icon: Icon }) => (
              <DropdownMenuItem key={value} onSelect={() => setTheme(value)}>
                <Icon />
                <span>{label}</span>
                {theme === value ? <span className="ml-auto size-1.5 rounded-full bg-foreground" aria-label="Selected" /> : null}
              </DropdownMenuItem>
            ))}
          </DropdownMenuSubContent>
        </DropdownMenuSub>
        <DropdownMenuSeparator />
        {LINKS.map(({ label, url, icon: Icon }) => (
          <DropdownMenuItem key={url} onSelect={() => void openUrl(url)}>
            <Icon />
            <span>{label}</span>
            <ArrowUpRight className="ml-auto text-faint" />
          </DropdownMenuItem>
        ))}
        <DropdownMenuSeparator />
        <DropdownMenuItem onSelect={() => void checkForUpdates({ interactive: true })}>
          <RefreshCw />
          <span>Check for updates</span>
        </DropdownMenuItem>
        <DropdownMenuItem disabled={busy > 0} onSelect={() => void relaunch()}>
          <RotateCw />
          <span>Restart Kontinue</span>
          {busy > 0 ? <span className="ml-auto text-caption text-faint">{busy} running</span> : null}
        </DropdownMenuItem>
        <DropdownMenuSeparator />
        <DropdownMenuItem variant="destructive" onSelect={() => void signOut()}>
          <LogOut />
          <span>Log out</span>
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
