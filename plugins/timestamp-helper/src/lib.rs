use std::{
   cell::RefCell,
   time::{
      SystemTime,
      UNIX_EPOCH,
   },
};

use sunbird::plugin::{
   commands::{
      Command,
      register_command,
   },
   log,
   ui::{
      Notification,
      notify,
   },
};

const VALID_STYLES: &[&str] = &["F", "f", "D", "d", "T", "t"];

const COMMON_OFFSETS_MIN: &[(&str, i64)] = &[
   ("UTC", 0),
   ("GMT", 0),
   ("WET", 0),
   ("WEST", 60),
   ("CET", 60),
   ("CEST", 120),
   ("EET", 120),
   ("EEST", 180),
   ("JST", 540),
   ("KST", 540),
   ("AEST", 600),
   ("AEDT", 660),
   ("EST", -300),
   ("EDT", -240),
   ("CST", -360),
   ("CDT", -300),
   ("MST", -420),
   ("MDT", -360),
   ("PST", -480),
   ("PDT", -420),
];

#[derive(Clone, sunbird_sdk::Settings)]
struct Options {
   #[setting(
      key = "defaultStyle",
      title = "Date and time style",
      description = "Choose how the main date and time is formatted in announcements (F: Long date and time, f: Short date and time, D: Long date, d: Short date, T: Time with seconds, t: Short time).",
      default = "F"
   )]
   default_style: String,

   #[setting(
      key = "defaultZone",
      title = "Default timezone",
      description = "Leave blank to use your device timezone, or enter a timezone code or offset.",
      default = ""
   )]
   default_zone: String,

   #[setting(
      key = "upcomingPrefix",
      title = "Upcoming event text",
      description = "Text placed before a future event timestamp.",
      default = "Event starts"
   )]
   upcoming_prefix: String,

   #[setting(
      key = "pastPrefix",
      title = "Past event text",
      description = "Text placed before a timestamp that has already passed.",
      default = "Event started/ended"
   )]
   past_prefix: String,
}

#[derive(Clone, Copy)]
enum TimezoneSpec {
   Local,
   OffsetMinutes(i64),
}

struct State {
   options: Options,
   _command: Command,
}

thread_local! {
   static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn now_unix_ms() -> i64 {
   SystemTime::now()
      .duration_since(UNIX_EPOCH)
      .map(|d| d.as_millis() as i64)
      .unwrap_or(0)
}

/// Returns the local UTC offset in minutes on platforms where `libc` / OS TZ is
/// unavailable in WASM; defaults to 0 (UTC) when WASM has no host TZ offset.
fn local_offset_minutes() -> i64 {
   0
}

fn build_failure_tutorial(reason: &str) -> String {
   [
      &format!("Command failed: {reason}"),
      "",
      "Quick Tutorial:",
      "1. Type /timestamp in chat and select Args.",
      "2. Write the time your event starts at.",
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
   ]
   .join("\n")
}

fn open_failure_popup(reason: &str) {
   let body = build_failure_tutorial(reason);
   notify(&Notification {
      title: "Timestamp Command Failed".to_owned(),
      body,
      duration_ms: 0,
   });
   log::info("[Timestamp] Timestamp command failed; displayed tutorial notification.");
}

fn parse_timezone_token(token: &str) -> Option<TimezoneSpec> {
   let clean = token.trim().trim_start_matches('@').to_ascii_uppercase();
   if clean.is_empty() {
      return None;
   }
   if clean == "LOCAL" {
      return Some(TimezoneSpec::Local);
   }
   if clean == "Z" {
      return Some(TimezoneSpec::OffsetMinutes(0));
   }

   let rest = clean
      .strip_prefix("UTC")
      .or_else(|| clean.strip_prefix("GMT"))
      .unwrap_or(&clean);

   if let Some((sign, digits)) = rest
      .strip_prefix('+')
      .map(|d| (1_i64, d))
      .or_else(|| rest.strip_prefix('-').map(|d| (-1_i64, d)))
   {
      let (hours, mins) = if let Some((h_str, m_str)) = digits.split_once(':') {
         if h_str.is_empty() || h_str.len() > 2 || m_str.len() != 2 {
            return None;
         }
         (h_str.parse::<i64>().ok()?, m_str.parse::<i64>().ok()?)
      } else if digits.len() <= 2 {
         (digits.parse::<i64>().ok()?, 0)
      } else if digits.len() == 4 {
         (
            digits[..2].parse::<i64>().ok()?,
            digits[2..].parse::<i64>().ok()?,
         )
      } else {
         return None;
      };

      if hours > 14 || mins > 59 {
         return None;
      }
      return Some(TimezoneSpec::OffsetMinutes(sign * (hours * 60 + mins)));
   }

   COMMON_OFFSETS_MIN
      .iter()
      .find(|(code, _)| *code == clean)
      .map(|(_, mins)| TimezoneSpec::OffsetMinutes(*mins))
}

fn parse_clock(s: &str) -> Option<(u32, u32, u32)> {
   let mut parts = s.trim().split(':');
   let h: u32 = parts.next()?.parse().ok()?;
   let m_str = parts.next()?;
   if m_str.len() != 2 {
      return None;
   }
   let m: u32 = m_str.parse().ok()?;
   let sec: u32 = match parts.next() {
      Some(sec_str) => {
         if sec_str.len() != 2 {
            return None;
         }
         sec_str.parse().ok()?
      }
      None => 0,
   };
   if parts.next().is_some() || h > 23 || m > 59 || sec > 59 {
      return None;
   }
   Some((h, m, sec))
}

fn parse_ymd(s: &str) -> Option<(i64, u32, u32)> {
   let mut parts = s.split('-');
   let y_str = parts.next()?;
   let m_str = parts.next()?;
   let d_str = parts.next()?;
   if parts.next().is_some() || y_str.len() != 4 || m_str.len() != 2 || d_str.len() != 2 {
      return None;
   }
   Some((
      y_str.parse().ok()?,
      m_str.parse().ok()?,
      d_str.parse().ok()?,
   ))
}

fn is_leap_year(year: i64) -> bool {
   (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

fn days_in_month(year: i64, month: u32) -> Option<u32> {
   match month {
      1 | 3 | 5 | 7 | 8 | 10 | 12 => Some(31),
      4 | 6 | 9 | 11 => Some(30),
      2 => Some(if is_leap_year(year) { 29 } else { 28 }),
      _ => None,
   }
}

/// Howard Hinnant's civil-from-days algorithm: returns `(year, month, day)` for
/// days since `1970-01-01`.
fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
   let z = days_since_epoch + 719_468;
   let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
   let doe = (z - era * 146_097) as u64;
   let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
   let y = (yoe as i64) + era * 400;
   let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
   let mp = (5 * doy + 2) / 153;
   let d = doy - (153 * mp + 2) / 5 + 1;
   let m = if mp < 10 { mp + 3 } else { mp - 9 };
   let year = y + if m <= 2 { 1 } else { 0 };
   (year, m as u32, d as u32)
}

/// Howard Hinnant's days-from-civil algorithm: days since `1970-01-01`.
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
   let y = year - if month <= 2 { 1 } else { 0 };
   let era = if y >= 0 { y } else { y - 399 } / 400;
   let yoe = (y - era * 400) as u64;
   let m = month as u64;
   let d = day as u64;
   let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
   let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
   era * 146_097 + (doe as i64) - 719_468
}

fn to_epoch_ms(
   year: i64,
   month: u32,
   day: u32,
   h: u32,
   m: u32,
   s: u32,
   tz: Option<TimezoneSpec>,
) -> Result<i64, String> {
   if h > 23 || m > 59 || s > 59 {
      return Err("Invalid time of day.".to_owned());
   }
   let max_day = days_in_month(year, month).unwrap_or(0);
   if day == 0 || day > max_day {
      return Err(format!(
         "\"{year:04}-{month:02}-{day:02}\" is not a valid calendar date."
      ));
   }

   let offset_min = match tz {
      Some(TimezoneSpec::OffsetMinutes(mins)) => mins,
      Some(TimezoneSpec::Local) | None => local_offset_minutes(),
   };

   let days = days_from_civil(year, month, day);
   let utc_secs =
      days * 86_400 + (h as i64) * 3_600 + (m as i64) * 60 + (s as i64) - offset_min * 60;
   Ok(utc_secs * 1_000)
}

fn relative_calendar_date(offset_days: i64, tz: Option<TimezoneSpec>) -> (i64, u32, u32) {
   let offset_min = match tz {
      Some(TimezoneSpec::OffsetMinutes(mins)) => mins,
      Some(TimezoneSpec::Local) | None => local_offset_minutes(),
   };
   let shifted_secs = now_unix_ms().div_euclid(1_000) + offset_min * 60;
   let base_days = shifted_secs.div_euclid(86_400) + offset_days;
   civil_from_days(base_days)
}

fn parse_when(input: &str, tz: Option<TimezoneSpec>) -> Result<i64, String> {
   let trimmed = input.trim();
   if trimmed.is_empty() {
      return Err("No date or time was entered.".to_owned());
   }

   let lower = trimmed.to_ascii_lowercase();
   if lower == "now" {
      return Ok(now_unix_ms());
   }

   if trimmed.len() == 10 && trimmed.bytes().all(|b| b.is_ascii_digit()) {
      let secs = trimmed
         .parse::<i64>()
         .map_err(|_| "Invalid Unix timestamp.".to_owned())?;
      return Ok(secs * 1_000);
   }

   if trimmed.len() == 13 && trimmed.bytes().all(|b| b.is_ascii_digit()) {
      return trimmed
         .parse::<i64>()
         .map_err(|_| "Invalid Unix timestamp.".to_owned());
   }

   // Relative day keywords: today, tomorrow, yesterday [HH:mm[:ss]]
   let (keyword, rest_clock) = match lower.split_once(char::is_whitespace) {
      Some((kw, rest)) => (kw, Some(rest.trim())),
      None => (lower.as_str(), None),
   };
   if matches!(keyword, "today" | "tomorrow" | "yesterday") {
      let offset_days = match keyword {
         "tomorrow" => 1,
         "yesterday" => -1,
         _ => 0,
      };
      let (h, m, s) = match rest_clock {
         Some(c) if !c.is_empty() => parse_clock(c)
            .ok_or_else(|| format!("Invalid time \"{c}\". Use 24-hour HH:mm (e.g. 19:00)."))?,
         _ => (0, 0, 0),
      };
      let (year, month, day) = relative_calendar_date(offset_days, tz);
      return to_epoch_ms(year, month, day, h, m, s, tz);
   }

   // YYYY-MM-DD[T| ]HH:mm[:ss][Z|+HH:MM|-HH:MM] or YYYY-MM-DD
   if trimmed.len() >= 10 {
      if let Some((year, month, day)) = parse_ymd(&trimmed[..10]) {
         let tail = &trimmed[10..];
         if tail.is_empty() {
            return to_epoch_ms(year, month, day, 0, 0, 0, tz);
         }

         let sep = tail.as_bytes()[0];
         if sep == b'T' || sep == b't' || sep == b' ' {
            let time_and_zone = tail[1..].trim_start();
            // Split inline Z or +/- offset if attached without space
            let (clock_part, inline_tz) =
               if let Some(stripped) = time_and_zone.strip_suffix(['Z', 'z']) {
                  (stripped, Some(TimezoneSpec::OffsetMinutes(0)))
               } else if let Some(pos) = time_and_zone.rfind(['+', '-']) {
                  let zone_str = &time_and_zone[pos..];
                  let parsed_tz = parse_timezone_token(zone_str)
                     .ok_or_else(|| format!("Invalid timezone offset \"{zone_str}\"."))?;
                  (&time_and_zone[..pos], Some(parsed_tz))
               } else {
                  (time_and_zone, None)
               };

            let (h, m, s) = parse_clock(clock_part).ok_or_else(|| {
               format!(
                  "Invalid time \"{clock_part}\". Use YYYY-MM-DD HH:mm (e.g. 2026-12-20 19:00)."
               )
            })?;

            return to_epoch_ms(year, month, day, h, m, s, inline_tz.or(tz));
         }
      }
   }

   Err(format!("Could not understand \"{trimmed}\"."))
}

fn execute_timestamp(raw_args: &str, options: &Options) -> Option<String> {
   let trimmed = raw_args.trim();
   if trimmed.is_empty() {
      open_failure_popup("No date or time was entered.");
      return None;
   }

   let style = if VALID_STYLES.contains(&options.default_style.trim()) {
      options.default_style.trim()
   } else {
      "F"
   };

   let raw_default_zone = options.default_zone.trim();
   let mut tz_spec: Option<TimezoneSpec> = None;
   let mut default_zone_error: Option<String> = None;

   if !raw_default_zone.is_empty() {
      match parse_timezone_token(raw_default_zone) {
         Some(parsed) => tz_spec = Some(parsed),
         None => {
            default_zone_error = Some(format!("Invalid default timezone \"{raw_default_zone}\"."))
         }
      }
   }

   let mut tokens: Vec<&str> = trimmed.split_whitespace().collect();
   if tokens.len() >= 2 {
      if let Some(last) = tokens.last().copied() {
         if let Some(override_tz) = parse_timezone_token(last) {
            tz_spec = Some(override_tz);
            default_zone_error = None;
            tokens.pop();
         }
      }
   }

   if let Some(err) = default_zone_error {
      open_failure_popup(&err);
      return None;
   }

   let when_text = tokens.join(" ");
   let target_ms = match parse_when(&when_text, tz_spec) {
      Ok(ms) => ms,
      Err(err) => {
         open_failure_popup(&err);
         return None;
      }
   };

   let is_past = target_ms < now_unix_ms();
   let unix_seconds = target_ms.div_euclid(1_000);

   let prefix = if is_past {
      let p = options.past_prefix.trim();
      if p.is_empty() { "Event started/ended" } else { p }
   } else {
      let p = options.upcoming_prefix.trim();
      if p.is_empty() { "Event starts" } else { p }
   };

   Some(format!(
      "{prefix} <t:{unix_seconds}:{style}> (<t:{unix_seconds}:R>)"
   ))
}

struct TimestampHelper;

#[sunbird_sdk::plugin(
   settings: Options,
   description: "Creates timestamps for events and shows a persistent, dismissible tutorial notification when /timestamp fails.",
   version: "1.7.7",
   author: "Toxin.Zero",
)]
impl Plugin for TimestampHelper {
   async fn init() -> Result<(), String> {
      let cmd = register_command(
         "timestamp",
         "Create an announcement timestamp for an event",
         |args: String| {
            STATE.with_borrow(|state| {
               state
                  .as_ref()
                  .and_then(|s| execute_timestamp(&args, &s.options))
            })
         },
      );
      STATE.set(Some(State {
         options: Options::load(),
         _command: cmd,
      }));
      Ok(())
   }

   async fn setting_changed(_key: OptionsKey, options: Options) {
      STATE.with_borrow_mut(|state| {
         if let Some(state) = state {
            state.options = options;
         }
      });
   }
}
