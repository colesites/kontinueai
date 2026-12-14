import { describe, expect, test } from "bun:test";
import { fromWallTime, nextDailyAt, nextWatchAt, wallTime } from "./lib/assistantSchedule";

const EVERY_DAY = [0, 1, 2, 3, 4, 5, 6];

describe("assistant schedule", () => {
	test("brief lands at the local time in the user's timezone", () => {
		// 2026-12-14 06:00 UTC = 07:00 in Lagos (UTC+1).
		const now = Date.UTC(2026, 11, 14, 6, 0);
		const at = nextDailyAt(now, "07:30", EVERY_DAY, "Africa/Lagos");
		expect(new Date(at).toISOString()).toBe("2026-12-14T06:30:00.000Z");
		// Already past today: tomorrow.
		const later = nextDailyAt(Date.UTC(2026, 11, 14, 7, 0), "07:30", EVERY_DAY, "Africa/Lagos");
		expect(new Date(later).toISOString()).toBe("2026-12-15T06:30:00.000Z");
	});

	test("weekdays only skips the weekend", () => {
		// Friday 2026-12-18 after the brief → Monday 2026-12-21.
		const at = nextDailyAt(Date.UTC(2026, 11, 18, 12), "08:00", [1, 2, 3, 4, 5], "UTC");
		expect(new Date(at).toISOString()).toBe("2026-12-21T08:00:00.000Z");
	});

	test("DST: New York 08:00 is 13:00 UTC in winter, 12:00 UTC in summer", () => {
		const winter = fromWallTime({ year: 2026, month: 1, day: 10, hour: 8, minute: 0 }, "America/New_York");
		const summer = fromWallTime({ year: 2026, month: 7, day: 10, hour: 8, minute: 0 }, "America/New_York");
		expect(new Date(winter).getUTCHours()).toBe(13);
		expect(new Date(summer).getUTCHours()).toBe(12);
		expect(wallTime(winter, "America/New_York").hour).toBe(8);
	});

	test("watch runs skip the night", () => {
		// 20:30 Lagos + 2h = 22:30 → next morning 07:00 Lagos (06:00 UTC).
		const at = nextWatchAt(Date.UTC(2026, 11, 14, 19, 30), 2, "Africa/Lagos");
		expect(new Date(at).toISOString()).toBe("2026-12-15T06:00:00.000Z");
		// Midday stays as is.
		const noon = Date.UTC(2026, 11, 14, 11);
		expect(nextWatchAt(noon, 2, "Africa/Lagos")).toBe(noon + 2 * 3_600_000);
	});

	test("bad input turns the schedule off", () => {
		expect(nextDailyAt(Date.now(), "25:00", EVERY_DAY, "UTC")).toBe(0);
		expect(nextDailyAt(Date.now(), "08:00", [], "UTC")).toBe(0);
	});
});
