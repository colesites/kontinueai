// Settings, Usage: what is left of your Kontinue plan and of the plans your own
// agents run on, how this week went, and credits for when a limit is reached.

import { CREDIT_PACKS, creditPackMicros } from "@repo/ai/lib/kode-usage";
import { getKodeModelById, KODE_MODEL_ID } from "@repo/ai/lib/kode";
import { WEB_CAPABILITY_INFO } from "@repo/core/web-research";
import { useMutation, useQuery } from "convex/react";
import { AlertTriangle, ExternalLink, Loader2 } from "lucide-react";
import { type FormEvent, type ReactNode, useMemo, useState } from "react";
import { Dialog, DialogBody, DialogContent, DialogFooter, fieldClassName } from "@/components/ui/dialog";
import { Switch } from "@/components/ui/switch";
import { formatReset, PLAN_LABEL, UsageBar, usagePercent } from "@/components/usage/KodeUsageCard";
import { updateSettings } from "@/lib/app-settings";
import { api, chatUsageApi } from "@/lib/convex-api";
import { cn } from "@/lib/utils";
import { webResearchApi } from "@/lib/web-research";
import { AgentPlanUsage } from "./AgentPlanUsage";
import { CreditCheckoutDialog } from "./CreditCheckoutDialog";
import { Card, LinkButton, openExternal, PillButton, Row, Segmented } from "./settings-ui";

const PRICING_URL = "https://chat.kontinueai.com/pricing";
const DAYS = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const usd = (micros: number) => `$${(micros / 1_000_000).toFixed(2)}`;
const share = (part: number, whole: number) => (whole > 0 ? Math.round((part / whole) * 100) : 0);
/** Local weekday, Monday first. */
const weekday = (date: Date) => (date.getDay() + 6) % 7;
const hourLabel = (hour: number) => new Date(2024, 0, 1, hour).toLocaleTimeString([], { hour: "numeric" });

function partOfDay(hour: number) {
  if (hour < 5 || hour >= 21) return "night";
  if (hour < 12) return "morning";
  return hour < 17 ? "afternoon" : "evening";
}

export function Meter({ label, detail, percent }: { label: ReactNode; detail?: string; percent: number | null }) {
  return (
    <div className="grid grid-cols-[minmax(0,1fr)_minmax(0,1.6fr)_72px] items-center gap-6 px-5 py-3">
      <div className="min-w-0">
        <p className="truncate text-body font-medium">{label}</p>
        {detail ? <p className="mt-0.5 truncate text-label text-muted-foreground">{detail}</p> : null}
      </div>
      <UsageBar pct={percent ?? 0} />
      <span className="tnum text-right text-label text-muted-foreground">{percent === null ? "Unknown" : `${percent}% used`}</span>
    </div>
  );
}

export function UsageSection() {
  const usage = useQuery(api.kodeUsage.getUsage, {});
  const history = useQuery(api.kodeUsage.getUsageHistory, {});
  if (usage === undefined || history === undefined) return <Loader2 className="mx-auto my-16 size-5 animate-spin text-muted-foreground" />;
  if (!usage || !history)
    return (
      <>
        <p className="mb-10 text-body text-muted-foreground">Sign in to see your Kontinue usage.</p>
        <AgentPlanUsage />
      </>
    );
  return (
    <>
      <Pace weekly={usage.weekly} models={history.models} />
      <Card
        title={
          <>
            Kontinue <span className="ml-1 text-label font-normal text-faint">{PLAN_LABEL[usage.plan]}</span>
          </>
        }
        action={
          usage.plan === "max" ? null : (
            <LinkButton onClick={() => openExternal(PRICING_URL)}>
              Upgrade <ExternalLink size={11} />
            </LinkButton>
          )
        }
      >
        <Meter label="Kode, 5 hours" detail={usage.session.resetAt === null ? "Starts with your first message" : formatReset(usage.session.resetAt)} percent={usagePercent(usage.session.used, usage.session.limit)} />
        <Meter label="Kode, this week" detail={formatReset(usage.weekly.resetAt)} percent={usagePercent(usage.weekly.used, usage.weekly.limit)} />
        {usage.relaxed.limit > 0 ? <Meter label="Kode 1.0 after a limit" detail="Its own weekly allowance" percent={usagePercent(usage.relaxed.used, usage.relaxed.limit)} /> : null}
        <ChatMeters />
      </Card>
      <WebResearchCard />
      <AgentPlanUsage />
      <Week history={history} />
      <Credits credits={usage.credits} />
    </>
  );
}

type Limit = { used: number; limit: number; resetAt: number };
type History = { hours: { hourStartMs: number; micros: number }[]; models: { modelId: string; micros: number }[] };

/** Only when this week's plan runs out before it resets at the current rate. */
function Pace({ weekly, models }: { weekly: Limit; models: History["models"] }) {
  const start = weekly.resetAt - 7 * 86_400_000;
  const rate = weekly.used / Math.max(Date.now() - start, 3_600_000);
  const out = new Date(rate > 0 ? start + weekly.limit / rate : Number.MAX_SAFE_INTEGER);
  if (weekly.used < weekly.limit * 0.15 || weekly.used >= weekly.limit || out.getTime() >= weekly.resetAt) return null;
  const top = models[0] ? getKodeModelById(models[0].modelId) : undefined;
  const topShare = models[0] ? share(models[0].micros, models.reduce((sum, model) => sum + model.micros, 0)) : 0;
  const heavy = top && top.id !== KODE_MODEL_ID && topShare >= 40;
  return (
    <div className="mb-10 flex items-center gap-3 rounded-2xl border border-caution/30 px-5 py-3">
      <AlertTriangle size={15} className="shrink-0 text-caution" />
      <p className="min-w-0 flex-1 text-body">
        At this pace Kode runs out {out.toLocaleDateString([], { weekday: "long" })} {partOfDay(out.getHours())}, before it resets.
        {heavy ? <span className="text-muted-foreground"> {top.name} used {topShare}% of it.</span> : null}
      </p>
      {heavy ? <PillButton onClick={() => updateSettings({ defaultKodeModel: KODE_MODEL_ID })}>Start threads with Kode 1.0</PillButton> : null}
    </div>
  );
}

/** Kontinue chat counts requests by the month, on every device. */
function ChatMeters() {
  const usage = useQuery(chatUsageApi.messages.getMonthlyUsage, {});
  if (!usage) return null;
  const now = new Date();
  const resets = formatReset(new Date(now.getFullYear(), now.getMonth() + 1, 1).getTime());
  return [
    { label: "Chat, K-AI 1.0", used: usage.kaiUsed, limit: usage.kaiLimit },
    { label: "Chat, standard models", used: usage.paidStandardUsed, limit: usage.paidStandardLimit },
    { label: "Chat, pro models", used: usage.paidPremiumUsed, limit: usage.paidPremiumLimit },
    { label: "Chat, frontier models", used: usage.frontierUsed, limit: usage.frontierLimit },
    { label: "Automatic imports", used: usage.monthlyImportUsed, limit: usage.monthlyImportLimit },
  ]
    .filter((row) => row.limit > 0)
    .map((row) => <Meter key={row.label} label={row.label} detail={`${row.used.toLocaleString()} of ${row.limit.toLocaleString()} this month. ${resets}`} percent={usagePercent(row.used, row.limit)} />);
}

/** Web research this month, shared with the web app. */
function WebResearchCard() {
  const usage = useQuery(webResearchApi.webResearch.getUsage, {});
  if (!usage?.configured) return null;
  const rows = usage.capabilities.filter((item) => !item.disabled);
  const missing = rows.filter((item) => !item.included);
  return (
    <Card title="Web research" action={<span className="text-label text-muted-foreground">{formatReset(usage.resetAt)}</span>}>
      {rows
        .filter((item) => item.included)
        .map((item) => (
          <Meter
            key={item.id}
            label={WEB_CAPABILITY_INFO[item.id].label}
            detail={`${item.used.toLocaleString()} of ${item.limit.toLocaleString()} ${WEB_CAPABILITY_INFO[item.id].unit}, ${item.remaining.toLocaleString()} left`}
            percent={usagePercent(item.used, item.limit)}
          />
        ))}
      <p className="px-5 py-3 text-label text-muted-foreground">
        Quick and web searches share {usage.searches.limit.toLocaleString()} a month, with {usage.searches.remaining.toLocaleString()} left.
        {missing.length ? ` Higher plans add ${missing.map((item) => WEB_CAPABILITY_INFO[item.id].label.toLowerCase()).join(", ")}.` : ""}
      </p>
    </Card>
  );
}

function Week({ history }: { history: History }) {
  const [view, setView] = useState<"days" | "hours">("days");
  const [at, setAt] = useState<{ day: number; hour?: number } | null>(null);
  const { days, grid, total } = useMemo(() => {
    const cells = DAYS.map(() => Array.from({ length: 24 }, () => 0));
    for (const { hourStartMs, micros } of history.hours) {
      const date = new Date(hourStartMs);
      cells[weekday(date)][date.getHours()] += micros;
    }
    const sums = cells.map((row) => row.reduce((sum, micros) => sum + micros, 0));
    return { grid: cells, days: sums, total: sums.reduce((sum, micros) => sum + micros, 0) };
  }, [history]);
  const modelTotal = history.models.reduce((sum, model) => sum + model.micros, 0);
  const today = weekday(new Date());
  const highest = Math.max(...days, 1);
  const busiest = Math.max(...grid.flat(), 1);
  const picked = at ? (at.hour === undefined ? days[at.day] : grid[at.day][at.hour]) : 0;

  if (!total)
    return (
      <Card title="Kode this week">
        <p className="px-5 py-3.5 text-body text-muted-foreground">Nothing used yet this week.</p>
      </Card>
    );
  return (
    <Card
      title="Kode this week"
      action={
        <Segmented
          value={view}
          options={[
            { value: "days", label: "Days" },
            { value: "hours", label: "Hours" },
          ]}
          onChange={setView}
        />
      }
    >
      {/* biome-ignore lint/a11y/noStaticElementInteractions: only clears the hover readout */}
      <div className="px-5 pt-4 pb-4" onMouseLeave={() => setAt(null)}>
        <p className="tnum mb-3 h-4 text-label text-muted-foreground" aria-live="polite">
          {at ? `${DAYS[at.day]}${at.hour === undefined ? "" : `, ${hourLabel(at.hour)}`}: ${share(picked, total)}% of the week` : view === "days" ? "Share of the week's usage" : "Usage by the hour"}
        </p>
        {view === "days" ? (
          <div className="grid grid-cols-7 border-b border-edge-strong">
            {days.map((micros, day) => (
              // biome-ignore lint/a11y/noStaticElementInteractions: hover readout, the value is in its label
              <div key={DAYS[day]} role="img" aria-label={`${DAYS[day]}: ${share(micros, total)}%`} onMouseEnter={() => setAt({ day })} className="group/day flex h-28 items-end justify-center">
                <div className={cn("w-6 rounded-t-[4px] transition-colors", at && at.day !== day ? "bg-foreground/40" : "bg-foreground/80")} style={{ height: micros ? `${Math.max(3, (micros / highest) * 100)}%` : 0 }} />
              </div>
            ))}
          </div>
        ) : (
          <div className="space-y-0.5">
            {grid.map((row, day) => (
              <div key={DAYS[day]} className="flex items-center gap-0.5">
                <span className="w-9 shrink-0 text-caption text-muted-foreground">{DAYS[day].slice(0, 3)}</span>
                {row.map((micros, hour) => (
                  // biome-ignore lint/suspicious/noArrayIndexKey: an hour is its index
                  <span key={hour} role="img" aria-label={`${DAYS[day]} ${hourLabel(hour)}: ${share(micros, total)}%`} onMouseEnter={() => setAt({ day, hour })} className="h-4 flex-1 rounded-[3px] bg-hover hover:ring-1 hover:ring-ring" style={micros ? { backgroundColor: `color-mix(in srgb, var(--foreground) ${Math.round(18 + 72 * (micros / busiest))}%, transparent)` } : undefined} />
                ))}
              </div>
            ))}
          </div>
        )}
        {view === "days" ? (
          <div className="mt-2 grid grid-cols-7 text-center text-caption text-muted-foreground">
            {DAYS.map((day, index) => (
              <span key={day} className={cn(index === today && "font-medium text-foreground")}>
                {day.slice(0, 3)}
              </span>
            ))}
          </div>
        ) : (
          <div className="mt-1.5 flex pl-9.5 text-caption text-muted-foreground">
            {[0, 6, 12, 18].map((hour) => (
              <span key={hour} className="flex-1">
                {hourLabel(hour)}
              </span>
            ))}
          </div>
        )}
      </div>
      {history.models.length ? (
        <div className="space-y-2.5 px-5 py-4">
          {history.models.slice(0, 6).map((model) => (
            <div key={model.modelId} className="grid grid-cols-[minmax(0,1fr)_minmax(0,1.6fr)_72px] items-center gap-6">
              <span className="truncate text-body">{getKodeModelById(model.modelId)?.name ?? model.modelId}</span>
              <span className="h-1.5 rounded-full bg-hover">
                <span className="block h-full rounded-full bg-foreground/80" style={{ width: `${share(model.micros, modelTotal)}%` }} />
              </span>
              <span className="tnum text-right text-label text-muted-foreground">{share(model.micros, modelTotal)}%</span>
            </div>
          ))}
        </div>
      ) : null}
    </Card>
  );
}

function Credits({ credits }: { credits: { balance: number; autoUse: boolean; monthSpent: number; monthlyLimit: number; monthResetAt: number } }) {
  const save = useMutation(api.kodeUsage.setCreditSettings);
  const [pack, setPack] = useState<{ id: string; label: string } | null>(null);
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState("");
  const amount = draft.trim() === "" ? Number.NaN : Number(draft);
  const saveLimit = async (event: FormEvent) => {
    event.preventDefault();
    if (!(amount >= 0)) return;
    await save({ monthlyLimitMicros: Math.round(amount * 1_000_000) });
    setEditing(false);
  };
  const resets = new Date(credits.monthResetAt).toLocaleDateString([], { month: "short", day: "numeric" });
  return (
    <Card title="Credits">
      <Row label="Balance" description="For any Kode model. Credits don't expire.">
        <span className="tnum text-lead font-semibold">{usd(credits.balance)}</span>
      </Row>
      <Row label="Keep going after a limit" description="Kode uses credits once your plan runs out.">
        <Switch checked={credits.autoUse} onCheckedChange={(autoUse) => void save({ autoUse })} />
      </Row>
      <Row label="Monthly limit" description={`${usd(credits.monthSpent)} of ${usd(credits.monthlyLimit)} spent. Resets ${resets}`}>
        <PillButton
          onClick={() => {
            setDraft(String(Math.round(credits.monthlyLimit / 1_000_000)));
            setEditing(true);
          }}
        >
          Change
        </PillButton>
      </Row>
      <Row label="Buy credits" description="Paid with Stripe, here in the app.">
        {CREDIT_PACKS.map((offer) => {
          const price = `$${offer.priceCents / 100}`;
          return (
            <PillButton key={offer.id} title={`${usd(creditPackMicros(offer))} of usage`} onClick={() => setPack({ id: offer.id, label: offer.bonusPercent > 0 ? `${price} for ${usd(creditPackMicros(offer))} of usage, including a ${offer.bonusPercent}% bonus.` : `${price} of usage.` })}>
              {price}
              {offer.bonusPercent > 0 ? <span className="font-normal text-muted-foreground">+{offer.bonusPercent}%</span> : null}
            </PillButton>
          );
        })}
      </Row>
      <CreditCheckoutDialog pack={pack} onClose={() => setPack(null)} />
      <Dialog open={editing} onOpenChange={setEditing}>
        <DialogContent title="Monthly credit limit" description="The most Kode can spend from your credits in a month. 0 never uses them." size="sm">
          <form onSubmit={(event) => void saveLimit(event)}>
            <DialogBody>
              {/* biome-ignore lint/a11y/noAutofocus: the dialog's one field */}
              <input autoFocus inputMode="decimal" aria-label="Monthly limit in dollars" value={draft} onChange={(event) => setDraft(event.target.value.replace(/[^\d.]/g, ""))} className={fieldClassName("tnum h-9")} />
            </DialogBody>
            <DialogFooter>
              <PillButton onClick={() => setEditing(false)}>Cancel</PillButton>
              <button type="submit" disabled={!(amount >= 0)} className="btn-primary h-8 rounded-lg px-3 text-label font-medium disabled:opacity-40">
                Save
              </button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>
    </Card>
  );
}
