export const PROVIDER_LABELS: Record<string, string> = {
	github: "GitHub",
	gmail: "Gmail",
	google_calendar: "Google Calendar",
	google_drive: "Google Drive",
	google_sheets: "Google Sheets",
	notion: "Notion",
	vercel: "Vercel",
	todoist: "Todoist",
	microsoft: "Microsoft 365",
};

export const DAY_LABELS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

export function providerLabel(provider: string | null | undefined): string {
	if (!provider) return "";
	return PROVIDER_LABELS[provider] ?? provider.replace(/_/g, " ");
}

export function formatWhen(at: number | null, timeZone?: string): string {
	if (!at) return "";
	try {
		return new Intl.DateTimeFormat(undefined, {
			weekday: "short",
			hour: "numeric",
			minute: "2-digit",
			timeZone,
		}).format(at);
	} catch {
		return new Date(at).toLocaleString();
	}
}

export function timeAgo(at: number): string {
	const minutes = Math.round((Date.now() - at) / 60_000);
	if (minutes < 1) return "just now";
	if (minutes < 60) return `${minutes}m ago`;
	const hours = Math.round(minutes / 60);
	if (hours < 24) return `${hours}h ago`;
	return `${Math.round(hours / 24)}d ago`;
}

/** "09:41" or "9:41 AM", as this device writes it. */
export function clock(at: number): string {
	return new Intl.DateTimeFormat(undefined, {
		hour: "numeric",
		minute: "2-digit",
	}).format(at);
}

/** The line between two days: "Today", "Yesterday", "Monday 28 December". */
export function dayLabel(at: number, now = Date.now()): string {
	const start = (moment: number) => new Date(moment).setHours(0, 0, 0, 0);
	const days = Math.round((start(now) - start(at)) / 86_400_000);
	if (days <= 0) return "Today";
	if (days === 1) return "Yesterday";
	return new Intl.DateTimeFormat(undefined, {
		weekday: "long",
		day: "numeric",
		month: "long",
	}).format(at);
}
