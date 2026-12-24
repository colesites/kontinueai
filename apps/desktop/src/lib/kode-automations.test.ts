import { expect, test } from "bun:test";
import { describeSchedule, nextRun } from "./kode-automations";

const at = (day: number, hours: number, minutes = 0) => new Date(2026, 10, day, hours, minutes).getTime();
// 2 November 2026 is a Monday.
const daily = { repeat: "daily", time: "09:00", day: 1 } as const;

test("daily runs later today or tomorrow", () => {
  expect(nextRun(daily, at(2, 8))).toBe(at(2, 9));
  expect(nextRun(daily, at(2, 9))).toBe(at(3, 9));
});

test("weekdays skip the weekend", () => {
  const weekdays = { ...daily, repeat: "weekdays" } as const;
  expect(nextRun(weekdays, at(6, 10))).toBe(at(9, 9));
  expect(nextRun(weekdays, at(7, 1))).toBe(at(9, 9));
});

test("weekly waits for its day", () => {
  const weekly = { repeat: "weekly", time: "17:30", day: 5 } as const;
  expect(nextRun(weekly, at(2, 8))).toBe(at(6, 17, 30));
  expect(nextRun(weekly, at(6, 17, 30))).toBe(at(13, 17, 30));
});

test("hourly keeps its minute", () => {
  const hourly = { repeat: "hourly", time: "00:15", day: 1 } as const;
  expect(nextRun(hourly, at(2, 8, 0))).toBe(at(2, 8, 15));
  expect(nextRun(hourly, at(2, 23, 15))).toBe(at(3, 0, 15));
});

test("schedules read as plain words", () => {
  expect(describeSchedule({ repeat: "hourly", time: "00:00", day: 0 })).toBe("Every hour");
  expect(describeSchedule({ repeat: "weekly", time: "17:30", day: 5 })).toStartWith("Fridays at");
});
