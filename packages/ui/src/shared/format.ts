import type { Category, Outcome } from "./api";

const DAY_MS = 86_400_000;

export function formatBytes(bytes: number): string {
  if (bytes >= 1e9) return `${(bytes / 1e9).toFixed(1)} GB`;
  return `${Math.max(1, Math.round(bytes / 1e6))} MB`;
}

export function formatSeconds(ms: number): string {
  return `${(ms / 1000).toFixed(1)} s`;
}

export function formatNumber(value: number): string {
  return Math.round(value).toLocaleString();
}

export function percent(share: number): string {
  return `${Math.round(share * 100)}%`;
}

export function plural(count: number, one: string, many = `${one}s`): string {
  return `${formatNumber(count)} ${count === 1 ? one : many}`;
}

/** The local calendar day (YYYY-MM-DD) of a timestamp taken at `offsetMin`. */
export function dayKey(unixSeconds: number, offsetMin: number): string {
  return new Date(unixSeconds * 1000 + offsetMin * 60_000).toISOString().slice(0, 10);
}

export function todayKey(now: Date = new Date()): string {
  return dayKey(now.getTime() / 1000, -now.getTimezoneOffset());
}

function parseDayKey(key: string): Date {
  return new Date(`${key}T00:00:00Z`);
}

export function dayLabel(key: string, today: string): string {
  if (key === today) return "Today";
  const yesterday = new Date(parseDayKey(today).getTime() - DAY_MS).toISOString().slice(0, 10);
  if (key === yesterday) return "Yesterday";
  const sameYear = key.slice(0, 4) === today.slice(0, 4);
  return parseDayKey(key).toLocaleDateString(undefined, {
    timeZone: "UTC",
    weekday: "long",
    day: "numeric",
    month: "long",
    year: sameYear ? undefined : "numeric",
  });
}

export function shortDate(key: string): string {
  return parseDayKey(key).toLocaleDateString(undefined, {
    timeZone: "UTC",
    day: "numeric",
    month: "short",
    year: "numeric",
  });
}

export function monthName(key: string): string {
  return parseDayKey(key).toLocaleDateString(undefined, { timeZone: "UTC", month: "short" });
}

export function timeOfDay(unixSeconds: number, offsetMin: number): string {
  return new Date(unixSeconds * 1000 + offsetMin * 60_000).toLocaleTimeString(undefined, {
    timeZone: "UTC",
    hour: "numeric",
    minute: "2-digit",
  });
}

export function dateTime(unixSeconds: number): string {
  return new Date(unixSeconds * 1000).toLocaleString(undefined, {
    dateStyle: "medium",
    timeStyle: "short",
  });
}

export function hourLabel(hour: number): string {
  const twelveHourClock = hour % 12 === 0 ? 12 : hour % 12;
  return `${twelveHourClock} ${hour < 12 ? "am" : "pm"}`;
}

export function greeting(hour: number): string {
  if (hour < 5) return "Working late";
  if (hour < 12) return "Good morning";
  if (hour < 18) return "Good afternoon";
  return "Good evening";
}

export const CATEGORY_LABELS: Record<Category, string> = {
  personal: "Personal",
  work: "Work",
  email: "Email",
  code: "Code",
  terminal: "Terminal",
  assistant: "AI assistant",
  document: "Document",
  other: "Other",
};

export function categoryLabel(name: string): string {
  return CATEGORY_LABELS[name as Category] ?? name;
}

export const OUTCOME_LABELS: Record<Outcome, string> = {
  pasted: "Typed into the app",
  copied: "Copied (no text box was focused)",
  cancelled: "Cancelled",
  failed: "Failed",
};
