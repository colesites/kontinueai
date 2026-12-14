// When the assistant runs next, in the user's own timezone. Pure functions so
// they can be tested; Convex's runtime has Intl with time zones.

const HOUR = 3_600_000;
const DAY = 24 * HOUR;

/** Day starts for watch runs; nothing runs overnight. */
export const WATCH_DAY_START = 7;
export const WATCH_DAY_END = 21;

export function isValidTimeZone(timeZone: string): boolean {
	try {
		new Intl.DateTimeFormat("en-US", { timeZone }).format(0);
		return true;
	} catch {
		return false;
	}
}

type Wall = { year: number; month: number; day: number; hour: number; minute: number; weekday: number };

const WEEKDAYS: Record<string, number> = { Sun: 0, Mon: 1, Tue: 2, Wed: 3, Thu: 4, Fri: 5, Sat: 6 };

/** The wall-clock time at `at` in `timeZone`. */
export function wallTime(at: number, timeZone: string): Wall {
	const parts = new Intl.DateTimeFormat("en-US", {
		timeZone,
		hourCycle: "h23",
		year: "numeric",
		month: "numeric",
		day: "numeric",
		hour: "numeric",
		minute: "numeric",
		weekday: "short",
	}).formatToParts(at);
	const get = (type: string) => parts.find((p) => p.type === type)?.value ?? "0";
	return {
		year: Number(get("year")),
		month: Number(get("month")),
		day: Number(get("day")),
		hour: Number(get("hour")) % 24,
		minute: Number(get("minute")),
		weekday: WEEKDAYS[get("weekday")] ?? 0,
	};
}

/** UTC ms for a wall-clock time in `timeZone` (handles DST shifts). */
export function fromWallTime(
	wall: { year: number; month: number; day: number; hour: number; minute: number },
	timeZone: string,
): number {
	const asUtc = Date.UTC(wall.year, wall.month - 1, wall.day, wall.hour, wall.minute);
	let guess = asUtc;
	for (let i = 0; i < 2; i++) {
		const seen = wallTime(guess, timeZone);
		const seenUtc = Date.UTC(seen.year, seen.month - 1, seen.day, seen.hour, seen.minute);
		guess += asUtc - seenUtc;
	}
	return guess;
}

export function parseTime(hhmm: string): { hour: number; minute: number } | null {
	const match = /^(\d{1,2}):(\d{2})$/.exec(hhmm.trim());
	if (!match) return null;
	const hour = Number(match[1]);
	const minute = Number(match[2]);
	if (hour > 23 || minute > 59) return null;
	return { hour, minute };
}

/** The next time after `now` that is `hhmm` local on one of `days` (0 = Sunday). */
export function nextDailyAt(now: number, hhmm: string, days: number[], timeZone: string): number {
	const time = parseTime(hhmm);
	if (!time || days.length === 0) return 0;
	for (let offset = 0; offset <= 8; offset++) {
		const date = wallTime(now + offset * DAY, timeZone);
		const at = fromWallTime({ ...date, hour: time.hour, minute: time.minute }, timeZone);
		if (at > now && days.includes(wallTime(at, timeZone).weekday)) return at;
	}
	return 0;
}

/** Next watch run: `everyHours` from now, moved to the morning if that lands overnight. */
export function nextWatchAt(now: number, everyHours: number, timeZone: string): number {
	const candidate = now + Math.max(1, everyHours) * HOUR;
	const hour = wallTime(candidate, timeZone).hour;
	if (hour >= WATCH_DAY_START && hour < WATCH_DAY_END) return candidate;
	return nextDailyAt(candidate - 1, `${WATCH_DAY_START}:00`, [0, 1, 2, 3, 4, 5, 6], timeZone);
}
