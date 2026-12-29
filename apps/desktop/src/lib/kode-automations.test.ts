import { expect, test } from "bun:test";
import { describeSchedule } from "./kode-automations";

test("schedules read as plain words", () => {
  expect(describeSchedule({ repeat: "hourly", time: "00:00", day: 0 })).toBe("Every hour");
  expect(describeSchedule({ repeat: "weekly", time: "17:30", day: 5 })).toStartWith("Fridays at");
});
