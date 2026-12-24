// The icon rail down the window's left edge: every screen, one click away.
// Its ⋯ menu picks what shows on it; the gear holds your account and the app.

import { Bell, Blocks, CalendarClock, Check, Ellipsis, ImageIcon, Layers, ListTodo, type LucideIcon, MessageCircle, MonitorSmartphone, PenTool, Sunrise } from "lucide-react";
import { type ReactNode, useState } from "react";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { updateSettings, useAppSettings } from "@/lib/app-settings";
import { type KodeTab, useKodeWorkspace } from "@/lib/kode-workspace";
import { cn } from "@/lib/utils";
import { AccountMenu } from "./AccountMenu";
import { AssistantCount, KodeCount, NoticeDot, QuietBoundary, TaskCount } from "./SidebarBadges";

type Place = { tab: KodeTab; label: string; icon: LucideIcon; badge?: ReactNode };

export const PLACES: Place[] = [
  { tab: "kode", label: "Workspaces", icon: Layers, badge: <KodeCount /> },
  { tab: "home", label: "Chat", icon: MessageCircle },
  { tab: "notifications", label: "Notifications", icon: Bell, badge: <NoticeDot /> },
  { tab: "tasks", label: "Tasks", icon: ListTodo, badge: <TaskCount /> },
  { tab: "automations", label: "Automations", icon: CalendarClock },
  { tab: "plugins", label: "Plugins", icon: Blocks },
  { tab: "design", label: "Design", icon: PenTool },
  { tab: "assistant", label: "Assistant", icon: Sunrise, badge: <AssistantCount /> },
  { tab: "canvas", label: "Canvas", icon: ImageIcon },
];

export const railButton =
  "relative grid size-[30px] shrink-0 place-items-center rounded-lg text-faint transition-colors row-hover hover:text-foreground data-[state=open]:bg-selected data-[state=open]:text-foreground";

export function AppRail() {
  const { activeTab, setActiveTab, isSettingsOpen, openSettings } = useKodeWorkspace();
  const { remoteControl, railHidden, railAutoHide } = useAppSettings();
  const [reached, setReached] = useState(false);
  // Kode can't be hidden, and the screen you are on always shows.
  const shown = PLACES.filter(({ tab }) => tab === "kode" || tab === activeTab || !railHidden.includes(tab));
  const toggle = (tab: KodeTab) =>
    updateSettings({ railHidden: railHidden.includes(tab) ? railHidden.filter((item) => item !== tab) : [...railHidden, tab] });

  const rail = (
    <nav aria-label="Main" className="flex h-full w-11 flex-col items-center bg-chrome pt-10 pb-1.5">
      <div className="no-scrollbar flex min-h-0 w-full flex-col items-center gap-2 overflow-y-auto pt-1">
        {shown.map(({ tab, label, icon: Icon, badge }) => {
          const active = activeTab === tab && !isSettingsOpen;
          return (
            <button
              key={tab}
              type="button"
              title={label}
              data-tooltip-side="right"
              aria-label={label}
              aria-current={active ? "page" : undefined}
              onClick={() => setActiveTab(tab)}
              className={cn(railButton, active && "bg-selected text-foreground hover:bg-selected")}
            >
              <Icon size={16} strokeWidth={1.6} />
              {badge ? <QuietBoundary>{badge}</QuietBoundary> : null}
            </button>
          );
        })}
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <button type="button" title="Customize the rail" data-tooltip-side="right" aria-label="Customize the rail" className={railButton}>
              <Ellipsis size={16} strokeWidth={1.6} />
            </button>
          </DropdownMenuTrigger>
          <DropdownMenuContent side="right" align="start" sideOffset={6} className="w-52">
            {PLACES.slice(1).map(({ tab, label, icon: Icon }) => (
              <DropdownMenuItem
                key={tab}
                onSelect={(event) => {
                  event.preventDefault();
                  toggle(tab);
                }}
              >
                <Icon />
                <span className="flex-1">{label}</span>
                {railHidden.includes(tab) ? null : <Check aria-label="Shown" />}
              </DropdownMenuItem>
            ))}
            <DropdownMenuSeparator />
            <DropdownMenuItem onSelect={() => updateSettings({ railAutoHide: !railAutoHide })}>
              <span className="flex-1 pl-[22px]">Auto-hide rail</span>
              {railAutoHide ? <Check aria-label="On" /> : null}
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
      </div>
      <div data-tauri-drag-region className="min-h-2 w-full flex-1" />
      <div className="flex flex-col items-center gap-2">
        <button
          type="button"
          title={remoteControl ? "Remote control is on" : "Use Kode from your phone"}
          data-tooltip-side="right"
          aria-label="Remote control"
          onClick={() => openSettings("remote")}
          className={railButton}
        >
          <MonitorSmartphone size={16} strokeWidth={1.6} />
          {remoteControl ? <span className="absolute top-1 right-1 size-1.5 rounded-full bg-success ring-2 ring-chrome" /> : null}
        </button>
        <AccountMenu />
      </div>
    </nav>
  );

  if (!railAutoHide) return <div className="relative z-20 h-full shrink-0">{rail}</div>;
  return (
    // Leaves a sliver at the edge that brings the rail back. The top strip
    // stays, so the traffic lights always sit on the app's own background.
    // biome-ignore lint/a11y/noStaticElementInteractions: hover only reveals buttons that keyboard focus reveals too
    <div
      className="relative z-40 h-full w-1.5 shrink-0"
      onPointerEnter={() => setReached(true)}
      onPointerLeave={() => setReached(false)}
      onFocus={() => setReached(true)}
      onBlur={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget)) setReached(false);
      }}
    >
      <div
        className={cn(
          "absolute inset-y-0 left-0 border-r border-edge transition-transform duration-(--motion-base) ease-(--ease-out) has-[[data-state=open]]:translate-x-0",
          reached ? "translate-x-0" : "-translate-x-full",
        )}
      >
        {rail}
      </div>
    </div>
  );
}
