// How an agent's use reads when there is no limit to show a percentage of.

import type { Spent } from "@/lib/agent-plan-usage";

const compact = new Intl.NumberFormat("en", { notation: "compact", maximumFractionDigits: 1 });
const count = (value: number) => (value >= 10_000 && value < 1_000_000 ? `${Math.round(value / 1000)}K` : compact.format(value));
const tokens = (value: number) => `${count(value)} tokens`;
const messages = (value: number) => `${count(value)} ${value === 1 ? "message" : "messages"}`;
const money = (value: number) => `$${value.toFixed(2)}`;

export const windowName = (days: number) => (days === 0 ? "Today" : `Last ${days} days`);

/** For the bar: the last 7 days in one number, or null for nothing. */
export function spentShort(spent: Spent[]): string | null {
  const week = spent.find((entry) => entry.days === 7);
  if (!week) return null;
  if (week.cost >= 0.005) return money(week.cost);
  if (week.tokens > 0) return tokens(week.tokens);
  return week.messages > 0 ? messages(week.messages) : null;
}

export function spentLong(spent: Spent): string {
  const parts = [spent.cost >= 0.005 ? money(spent.cost) : "", spent.tokens > 0 ? tokens(spent.tokens) : "", spent.messages > 0 ? messages(spent.messages) : ""];
  return parts.filter(Boolean).slice(0, 2).join(", ") || "Nothing";
}
