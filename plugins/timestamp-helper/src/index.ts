type LogLevel = "debug" | "info" | "warn" | "error";

interface ClockParts {
  h: number;
  m: number;
  s: number;
}

type TimezoneSpec =
  | { kind: "local" }
  | { kind: "offset"; minutes: number; label: string };

interface ParseResult {
  ms?: number;
  error?: string;
}

const STYLE_OPTIONS = [
  { value: "F", label: "Long date and time" },
  { value: "f", label: "Short date and time" },
  { value: "D", label: "Long date" },
  { value: "d", label: "Short date" },
  { value: "T", label: "Time with seconds" },
  { value: "t", label: "Short time" },
];

const VALID_STYLES = STYLE_OPTIONS.map((o) => o.value);

const COMMON_OFFSETS_MIN: Record<string, number> = {
  UTC: 0,
  GMT: 0,
  WET: 0,
  WEST: 60,
  CET: 60,
  CEST: 120,
  EET: 120,
  EEST: 180,
  JST: 540,
  KST: 540,
  AEST: 600,
  AEDT: 660,
  EST: -300,
  EDT: -240,
  CST: -360,
  CDT: -300,
  MST: -420,
  MDT: -360,
  PST: -480,
  PDT: -420,
};

let unloading = false;
let removeCommand: (() => void) | null = null;

function log(level: LogLevel, message: string): void {
  phoenix.log[level](`[Timestamp] ${message}`);
}

const settings = phoenix.settings.define({
  defaultStyle: {
    type: "select",
    title: "Date and time style",
    description: "Choose how the main date and time is formatted in announcements.",
    options: STYLE_OPTIONS,
    default: "F",
  },
  defaultZone: {
    type: "text",
    title: "Default timezone",
    description: "Leave blank to use your device timezone, or enter a timezone code or offset.",
    default: "",
  },
  upcomingPrefix: {
    type: "text",
    title: "Upcoming event text",
    description: "Text placed before a future event timestamp.",
    default: "Event starts",
  },
  pastPrefix: {
    type: "text",
    title: "Past event text",
    description: "Text placed before a timestamp that has already passed.",
    default: "Event started/ended",
  },
});

function buildFailureTutorial(reason: string): string {
  return [
    `Command failed: ${reason}`,
    "",
    "Quick Tutorial:",
    "1. Type /timestamp in chat and select Args.",
    "2. Write the time your events starts at.",
    "3. Optionally add a timezone at the end (such as UTC, CET, CEST, EST, PST, +01:00, or -05:00).",
    "4. Press Enter to send.",
    "",
    "Examples:",
    "• /timestamp 2026-12-20 19:00 UTC",
    "• /timestamp 2026-12-20 14:00 EST",
    "• /timestamp tomorrow 21:00 CET",
    "• /timestamp now",
    "",
    "Announcement output:",
    "• Future: Event starts <date & time> (<relative time>)",
    "• Past: Event started/ended <date & time> (<relative time>)",
    "• Change the date/time style in Plugin Settings.",
  ].join("\n");
}

function openFailurePopup(reason: string): void {
  if (unloading) return;

  const text = buildFailureTutorial(reason);

  try {
    // notify() creates Phoenix's dismissible notification banner.
    // durationMs: 0 disables auto-dismiss, so it remains visible until
    // the user dismisses it manually (the desktop banner has an X button).
    phoenix.ui.notify({
      title: "Timestamp Command Failed",
      body: text,
      durationMs: 0,
    });
    return;
  } catch {
    log("warn", "Could not open persistent failure notification.");
  }

  log("info", "Timestamp command failed and notification could not be shown.");
}

function formatOffsetLabel(offsetMinutes: number): string {
  if (offsetMinutes === 0) return "UTC";
  const sign = offsetMinutes > 0 ? "+" : "-";
  const abs = Math.abs(offsetMinutes);
  const hh = String(Math.floor(abs / 60)).padStart(2, "0");
  const mm = String(abs % 60).padStart(2, "0");
  return `UTC${sign}${hh}:${mm}`;
}

function parseTimezoneToken(token: string): TimezoneSpec | null {
  if (!token) return null;
  const clean = token.trim().replace(/^@/, "").toUpperCase();

  if (clean === "LOCAL") {
    return { kind: "local" };
  }

  if (clean === "Z") {
    return { kind: "offset", minutes: 0, label: "UTC" };
  }

  const offsetMatch = clean.match(/^(?:UTC|GMT)?([+-])(\d{1,2})(?::?(\d{2}))?$/);
  if (offsetMatch) {
    const sign = offsetMatch[1] === "-" ? -1 : 1;
    const hours = Number(offsetMatch[2]);
    const mins = offsetMatch[3] ? Number(offsetMatch[3]) : 0;
    if (hours > 14 || mins > 59) return null;
    const total = sign * (hours * 60 + mins);
    return { kind: "offset", minutes: total, label: formatOffsetLabel(total) };
  }

  if (Object.prototype.hasOwnProperty.call(COMMON_OFFSETS_MIN, clean)) {
    const mins = COMMON_OFFSETS_MIN[clean];
    return { kind: "offset", minutes: mins, label: `${clean} (${formatOffsetLabel(mins)})` };
  }

  return null;
}

function parseClock(str: string): ClockParts | null {
  const match = str.trim().match(/^(\d{1,2}):(\d{2})(?::(\d{2}))?$/);
  if (!match) return null;
  const h = Number(match[1]);
  const m = Number(match[2]);
  const s = match[3] ? Number(match[3]) : 0;
  if (h > 23 || m > 59 || s > 59) return null;
  return { h, m, s };
}

function isValidCalendarDate(year: number, month: number, day: number): boolean {
  const d = new Date(Date.UTC(year, month - 1, day));
  return (
    d.getUTCFullYear() === year &&
    d.getUTCMonth() === month - 1 &&
    d.getUTCDate() === day
  );
}

function getRelativeCalendarDate(offsetDays: number, tzSpec: TimezoneSpec | null): {
  year: number;
  month: number;
  day: number;
} {
  if (tzSpec && tzSpec.kind === "offset") {
    const shifted = new Date(Date.now() + tzSpec.minutes * 60 * 1000);
    shifted.setUTCDate(shifted.getUTCDate() + offsetDays);
    return {
      year: shifted.getUTCFullYear(),
      month: shifted.getUTCMonth() + 1,
      day: shifted.getUTCDate(),
    };
  }

  const base = new Date();
  base.setDate(base.getDate() + offsetDays);
  return {
    year: base.getFullYear(),
    month: base.getMonth() + 1,
    day: base.getDate(),
  };
}

function toEpochMs(
  year: number,
  month: number,
  day: number,
  h: number,
  m: number,
  s: number,
  tzSpec: TimezoneSpec | null
): ParseResult {
  if (h > 23 || m > 59 || s > 59) {
    return { error: "Invalid time of day." };
  }

  if (!isValidCalendarDate(year, month, day)) {
    return {
      error: `"${year}-${String(month).padStart(2, "0")}-${String(day).padStart(2, "0")}" is not a valid calendar date.`,
    };
  }

  if (tzSpec && tzSpec.kind === "offset") {
    const utcMs = Date.UTC(year, month - 1, day, h, m, s, 0) - tzSpec.minutes * 60 * 1000;
    return { ms: utcMs };
  }

  const localMs = new Date(year, month - 1, day, h, m, s, 0).getTime();
  if (!Number.isFinite(localMs)) {
    return { error: "Could not calculate that local date and time." };
  }
  return { ms: localMs };
}

function extractArgsAndZone(rawArgs: unknown): {
  text: string;
  style: string;
  tzSpec: TimezoneSpec | null;
  error?: string;
} {
  let text = String(rawArgs || "").trim();
  const style = VALID_STYLES.includes(settings.defaultStyle) ? settings.defaultStyle : "F";

  const rawDefaultZone = String(settings.defaultZone || "").trim();
  let tzSpec: TimezoneSpec | null = null;
  let defaultZoneError: string | undefined;

  if (rawDefaultZone) {
    const parsedDefault = parseTimezoneToken(rawDefaultZone);
    if (parsedDefault) {
      tzSpec = parsedDefault;
    } else {
      defaultZoneError = `Invalid default timezone "${rawDefaultZone}".`;
    }
  }

  const parts = text.split(/\s+/).filter(Boolean);
  if (parts.length >= 2) {
    const lastToken = parts[parts.length - 1];
    const maybeTz = parseTimezoneToken(lastToken);
    if (maybeTz) {
      tzSpec = maybeTz;
      defaultZoneError = undefined;
      parts.pop();
      text = parts.join(" ");
    }
  }

  if (defaultZoneError) {
    return { text, style, tzSpec: null, error: defaultZoneError };
  }

  return { text, style, tzSpec };
}

function parseWhen(input: string, tzSpec: TimezoneSpec | null): ParseResult {
  const trimmed = input.trim();
  if (!trimmed) {
    return { error: "No date or time was entered." };
  }

  const lower = trimmed.toLowerCase();

  if (lower === "now") {
    return { ms: Date.now() };
  }

  if (/^\d{10}$/.test(trimmed)) {
    return { ms: Number(trimmed) * 1000 };
  }

  if (/^\d{13}$/.test(trimmed)) {
    return { ms: Number(trimmed) };
  }

  const relMatch = lower.match(/^(today|tomorrow|yesterday)(?:\s+(.+))?$/);
  if (relMatch) {
    const offsetDays =
      relMatch[1] === "tomorrow" ? 1 : relMatch[1] === "yesterday" ? -1 : 0;
    const clock = relMatch[2] ? parseClock(relMatch[2]) : { h: 0, m: 0, s: 0 };
    if (!clock) {
      return { error: `Invalid time "${relMatch[2].trim()}". Use 24-hour HH:mm (e.g. 19:00).` };
    }

    const calDate = getRelativeCalendarDate(offsetDays, tzSpec);
    return toEpochMs(
      calDate.year,
      calDate.month,
      calDate.day,
      clock.h,
      clock.m,
      clock.s,
      tzSpec
    );
  }

  const isoWithOffset = trimmed.match(
    /^(\d{4})-(\d{2})-(\d{2})[T\s](\d{2}):(\d{2})(?::(\d{2}))?(Z|[+-]\d{2}:?\d{2})$/i
  );
  if (isoWithOffset) {
    const year = Number(isoWithOffset[1]);
    const month = Number(isoWithOffset[2]);
    const day = Number(isoWithOffset[3]);
    const h = Number(isoWithOffset[4]);
    const m = Number(isoWithOffset[5]);
    const s = isoWithOffset[6] ? Number(isoWithOffset[6]) : 0;
    const inlineTz = parseTimezoneToken(isoWithOffset[7]);
    if (!inlineTz) {
      return { error: `Invalid timezone offset "${isoWithOffset[7]}".` };
    }
    return toEpochMs(year, month, day, h, m, s, inlineTz);
  }

  const ymdMatch = trimmed.match(/^(\d{4})-(\d{2})-(\d{2})(?:[T\s]+(.+))?$/);
  if (ymdMatch) {
    const year = Number(ymdMatch[1]);
    const month = Number(ymdMatch[2]);
    const day = Number(ymdMatch[3]);
    const clock = ymdMatch[4] ? parseClock(ymdMatch[4]) : { h: 0, m: 0, s: 0 };
    if (!clock) {
      return {
        error: `Invalid time "${ymdMatch[4].trim()}". Use YYYY-MM-DD HH:mm (e.g. 2026-12-20 19:00).`,
      };
    }
    return toEpochMs(year, month, day, clock.h, clock.m, clock.s, tzSpec);
  }

  return {
    error: `Could not understand "${trimmed}".`,
  };
}

function executeTimestamp(args: unknown): string | undefined {
  if (unloading) return undefined;

  try {
    const trimmed = String(args || "").trim();

    if (!trimmed) {
      openFailurePopup("No date or time was entered.");
      return undefined;
    }

    const opts = extractArgsAndZone(trimmed);
    if (opts.error) {
      openFailurePopup(opts.error);
      return undefined;
    }

    const parsed = parseWhen(opts.text, opts.tzSpec);

    if (parsed.error || parsed.ms === undefined) {
      openFailurePopup(parsed.error || "Could not parse the date or time.");
      return undefined;
    }

    const nowMs = Date.now();
    const isPast = parsed.ms < nowMs;
    const unixSeconds = Math.floor(parsed.ms / 1000);

    const prefix = isPast
      ? (settings.pastPrefix || "Event started").trim()
      : (settings.upcomingPrefix || "Event starts").trim();

    const datePart = `<t:${unixSeconds}:${opts.style}>`;
    const relativePart = `<t:${unixSeconds}:R>`;

    return `${prefix} ${datePart} (${relativePart})`;
  } catch (error) {
    log("error", `Unexpected error in /timestamp: ${error}`);
    openFailurePopup("An unexpected error occurred while building the timestamp.");
    return undefined;
  }
}

removeCommand = phoenix.commands.register({
  name: "timestamp",
  description: "Create an announcement timestamp for an event",

  execute(args: unknown) {
    return executeTimestamp(args);
  },
});

phoenix.onUnload(() => {
  unloading = true;

  if (typeof removeCommand === "function") {
    try {
      removeCommand();
    } catch (error) {
      log("debug", `Could not unregister /timestamp command: ${error}`);
    }
    removeCommand = null;
  }
});
