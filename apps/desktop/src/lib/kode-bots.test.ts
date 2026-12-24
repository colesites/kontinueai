import { expect, test } from "bun:test";
import { botLine, botPrompt, type BotState, forgetBot, saveBot } from "./kode-bots";

const idle: BotState = { attention: null, activity: "Reading files", work: [] };
const digest = { name: "Morning digest", lastRunAt: 50, nextRunAt: 100, enabled: true };
const at = () => "at 8:30 AM";

test("the line under a bot says what matters most", () => {
  const bot = { job: "Keep me up to date. Be brief." };
  expect(botLine(bot, idle, at)).toBe("Keep me up to date.");
  expect(botLine({ job: "" }, idle, at)).toBe("Ready for work");
  expect(botLine(bot, { ...idle, work: [digest] }, at)).toBe("Morning digest at 8:30 AM");
  expect(botLine(bot, { ...idle, work: [{ ...digest, enabled: false }] }, at)).toBe("Keep me up to date.");
  expect(botLine(bot, { ...idle, attention: "working" }, at)).toBe("Reading files");
  expect(botLine(bot, { ...idle, attention: "needs" }, at)).toBe("Needs you");
});

test("finished work is named after the schedule that ran last", () => {
  const older = { ...digest, name: "Upkeep", lastRunAt: 10 };
  expect(botLine({ job: "" }, { ...idle, attention: "done", work: [older, digest] }, at)).toBe("Morning digest is ready");
  expect(botLine({ job: "" }, { ...idle, attention: "done" }, at)).toBe("Has an answer for you");
});

test("only the bot's own thread says who it is", () => {
  const bot = saveBot({ name: "Scout", face: 0, job: "Watch the build.", projectPath: null, modelId: "kode", mode: "supervised", webhooks: [] });
  expect(botPrompt(null)).toBe("");
  expect(botPrompt("someone-else")).toBe("");
  forgetBot(bot.id);
});
