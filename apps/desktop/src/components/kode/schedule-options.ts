// The choices every schedule form offers.

import type { Repeat } from "@/lib/kode-automations";
import { KODE_AGENT_MODES } from "@/lib/kode-tools";

export const REPEAT_OPTIONS: { value: Repeat; label: string }[] = [
  { value: "hourly", label: "Hourly" },
  { value: "daily", label: "Daily" },
  { value: "weekdays", label: "Weekdays" },
  { value: "weekly", label: "Weekly" },
];

export const DAY_OPTIONS = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"].map((label, index) => ({ value: String(index), label }));

/** What an agent may do alone. Plan only proposes, so it isn't offered here. */
export const MODE_OPTIONS = KODE_AGENT_MODES.filter((mode) => mode.id !== "plan").map(({ id, label, description }) => ({ value: id, label, description }));
