import { cronJobs } from "convex/server";
import { internal } from "./_generated/api";

const crons = cronJobs();

// Check every minute for task reminders that have crossed their fire time.
crons.interval(
  "dispatch task reminders",
  { minutes: 1 },
  internal.tasks.dispatchDueReminders,
  {},
);

// Kode remote control: expire commands a computer never picked up and drop
// finished ones (kodeRemote.ts).
crons.interval(
  "clean up kode remote commands",
  { minutes: 5 },
  internal.kodeRemote.cleanup,
  {},
);

// Assistant: morning briefs and watch runs whose time has come (assistant.ts).
crons.interval(
  "dispatch assistant runs",
  { minutes: 5 },
  internal.assistant.dispatchDue,
  {},
);

// Temporary chats left open in a closed tab (chats.ts).
crons.interval(
  "clean up temporary chats",
  { hours: 1 },
  internal.chats.cleanupTemporaryChats,
  {},
);

// Web research: give back what crashed requests took, drop old results.
crons.interval(
  "sweep web research",
  { minutes: 5 },
  internal.webResearch.sweep,
  {},
);

export default crons;
