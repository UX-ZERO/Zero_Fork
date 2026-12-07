use std::{
   cell::{
      Cell,
      RefCell,
   },
   collections::BTreeMap,
};

use exports::sunbird::plugin::{
   discord_write_handler::RequestVerdict,
   ui_handler::Event,
};
use sunbird::plugin::{
   discord::{
      Endpoint,
      Interceptor,
      Method,
      Pattern,
      Request,
      Route,
   },
   discord_write::intercept_requests,
   entities::Body,
   host::{
      defer,
      now,
   },
   log::{
      write,
      Level,
   },
   settings::{
      self,
      Kind,
      Spec,
      SwitchSpec,
      Value as SettingValue,
   },
   storage,
   types::Place,
   ui::{
      Align,
      Button,
      ButtonStyle,
      Component,
      Mounted,
      Node,
      Scroll,
      Space,
      Stack,
      Text,
      TextStyle,
      copy,
      open_page,
      toast,
   },
};

const STATS_KEY: &str = "blocked-history-v1";
const MAX_HISTORY_ENTRIES: usize = 1_000;

const SETTING_BLOCK_ALL: &str = "blockAllTelemetry";
const SETTING_BADGE_COMPATIBILITY: &str = "allowBadgeTelemetry";
const SETTING_NOTIFY: &str = "notifyBlockedRequests";
const SETTING_KEEP_STATS: &str = "keepStatistics";
const SETTING_SHOW_REPORT: &str = "showDetailedReport";
const SETTING_RESET_STATS: &str = "resetStatistics";
const REQUIRED_ROUTE_KEYS: [&str; 5] = [
   "science",
   "metrics",
   "track",
   "telemetry",
   "analytics",
];

const LEGACY_GAME_DETECTION_KEY: &str = "gameDetection";

#[derive(Clone, Copy, sunbird_sdk::Tag)]
enum Hook {
   Science,

   // One prefix interceptor handles both /metrics/v2 and /metrics.
   // The tag is also used by deferred notifications for the v2 route.
   MetricsV2,

   // This tag is used by deferred notifications for the legacy /metrics route.
   Metrics,

   Track,
   Telemetry,
   Analytics,

   ReportPage,
   ReportCopy,
   ReportRefresh,
}

#[derive(Clone, Copy)]
struct RouteInfo {
   tag: Hook,
   key: &'static str,
   method: Method,
   path: &'static str,
   title: &'static str,
   badge_related: bool,
}

const ROUTES: [RouteInfo; 6] = [
   RouteInfo {
      tag: Hook::Science,
      key: "science",
      method: Method::Post,
      path: "/science",
      title: "Discord analytics events",
      badge_related: true,
   },
   RouteInfo {
      tag: Hook::MetricsV2,
      key: "metricsV2",
      method: Method::Post,
      path: "/metrics/v2",
      title: "Client metrics v2",
      badge_related: false,
   },
   RouteInfo {
      tag: Hook::Metrics,
      key: "metrics",
      method: Method::Post,
      path: "/metrics",
      title: "Client metrics",
      badge_related: false,
   },
   RouteInfo {
      tag: Hook::Track,
      key: "track",
      method: Method::Post,
      path: "/track",
      title: "Legacy tracking events",
      badge_related: false,
   },
   RouteInfo {
      tag: Hook::Telemetry,
      key: "telemetry",
      method: Method::Post,
      path: "/telemetry",
      title: "Additional telemetry",
      badge_related: false,
   },
   RouteInfo {
      tag: Hook::Analytics,
      key: "analytics",
      method: Method::Post,
      path: "/analytics",
      title: "Additional analytics",
      badge_related: false,
   },
];

#[derive(Clone, Copy)]
struct Options {
   block_all_telemetry: bool,
   allow_badge_telemetry: bool,
   notify_blocked_requests: bool,
   keep_statistics: bool,
}

impl Options {
   fn load() -> Self {
      Self {
         block_all_telemetry: read_switch(SETTING_BLOCK_ALL, true),
         allow_badge_telemetry: read_switch(SETTING_BADGE_COMPATIBILITY, false),
         notify_blocked_requests: read_switch(SETTING_NOTIFY, false),
         keep_statistics: read_switch(SETTING_KEEP_STATS, false),
      }
   }
}

fn read_switch(key: &str, default: bool) -> bool {
   match settings::get(key) {
      SettingValue::Switch(value) => value,
      _ => default,
   }
}

fn define_settings() {
   settings::define(&[
      switch_setting(
         SETTING_BLOCK_ALL,
         "Block all Telemetry",
         "Blocks every telemetry endpoint monitored by this plugin. Enabled by default.",
         true,
      ),
      switch_setting(
         SETTING_BADGE_COMPATIBILITY,
         "Allow Telemetry necessary for badge progression",
         "Allows POST /science while keeping the other monitored telemetry endpoints blocked. /science is a broad analytics endpoint, not a documented badge-only endpoint; this is best-effort compatibility and may allow unrelated analytics.",
         false,
      ),
      switch_setting(
         SETTING_NOTIFY,
         "Receive a toast when a request gets blocked",
         "Shows a detailed Phoenix toast for each blocked request, including its endpoint, timestamp and payload size.",
         false,
      ),
      Spec {
         key: SETTING_SHOW_REPORT.to_owned(),
         title: "Show Detailed Report".to_owned(),
         description: Some(
            "Opens a page with the blocked-request history, timestamps and endpoint statistics. The page includes a copy button."
               .to_owned(),
         ),
         kind: Kind::Button(None),
      },
      switch_setting(
         SETTING_KEEP_STATS,
         "Keep statistics after restart",
         "Saves the blocked-request history and counters locally so they are restored when Phoenix starts again. Disabled by default.",
         false,
      ),
      Spec {
         key: SETTING_RESET_STATS.to_owned(),
         title: "Reset Statistics".to_owned(),
         description: Some(
            "Resets the blocked-request history and every counter to zero. The result is checked before a success message is shown."
               .to_owned(),
         ),
         kind: Kind::Button(None),
      },
   ]);
}

fn switch_setting(key: &str, title: &str, description: &str, default: bool) -> Spec {
   Spec {
      key: key.to_owned(),
      title: title.to_owned(),
      description: Some(description.to_owned()),
      kind: Kind::Switch(SwitchSpec {
         default,
         holds: None,
      }),
   }
}

#[derive(Clone, Default, sunbird_sdk::FromJson, sunbird_sdk::ToJson)]
struct BlockedRequest {
   #[json(default)]
   timestamp_ms: u64,
   #[json(default)]
   method: String,
   #[json(default)]
   path: String,
   #[json(default)]
   route_key: String,
   #[json(default)]
   title: String,
   #[json(default)]
   body_bytes: u64,
}

#[derive(Clone, Default, sunbird_sdk::FromJson, sunbird_sdk::ToJson)]
struct Statistics {
   #[json(default)]
   total_blocked: u64,
   #[json(default)]
   started_at_ms: u64,
   #[json(default)]
   route_counts: BTreeMap<String, u64>,
   #[json(default)]
   history: Vec<BlockedRequest>,
}

impl Statistics {
   fn fresh() -> Self {
      let mut stats = Self {
         started_at_ms: now(),
         ..Self::default()
      };

      stats.ensure_routes();
      stats
   }

   /// Adds counters for the currently monitored routes.
   //
   /// Retired routes are deliberately not recreated here. In particular, gameDetection is only accepted by the migration code below.
   fn ensure_routes(&mut self) {
      for route in ROUTES {
         self.route_counts
            .entry(route.key.to_owned())
            .or_insert(0);
      }

      if self.started_at_ms == 0 {
         self.started_at_ms = now();
      }
   }

   /// Reject malformed or internally inconsistent snapshots rather than silently treating them as empty statistics and overwriting old data.
   ///
   /// The validator accepts the retired gameDetection counter and its history solely so they can be removed safely by the migration step.
   fn is_valid(&self) -> bool {
      if self.started_at_ms == 0
         || self.history.len() > MAX_HISTORY_ENTRIES
         || self.history.len() as u64 > self.total_blocked
      {
         return false;
      }

      // These counters were part of the original statistics format.
      for key in REQUIRED_ROUTE_KEYS {
         if !self.route_counts.contains_key(key) {
            return false;
         }
      }

      // Only current routes and the retired gameDetection counter are valid.
      // Unknown keys indicate a malformed or incompatible snapshot.
      if self.route_counts.keys().any(|key| {
         !ROUTES.iter().any(|route| route.key == key.as_str())
            && key.as_str() != LEGACY_GAME_DETECTION_KEY
      }) {
         return false;
      }

      // All stored counters must add up to the stored total. This includes the retired gameDetection counter before it is removed by migration.
      let counted_total = self.route_counts.values().fold(
         0_u64,
         |total, count| total.saturating_add(*count),
      );

      if counted_total != self.total_blocked {
         return false;
      }

      // Check that every history entry describes a known current or supported legacy route, and that retained history does not exceed its counter.
      let mut history_counts: BTreeMap<String, u64> = BTreeMap::new();

      for entry in &self.history {
         if entry.timestamp_ms == 0 {
            return false;
         }

         let valid_route_entry = if entry.route_key == LEGACY_GAME_DETECTION_KEY {
            // Previous version incorrectly treated the game catalogue as telemetry. Accept its exact historical shape for migration.
            entry.method == "GET"
               && entry.path == "/applications/detectable"
               && entry.title == "Game-detection catalogue"
         } else if let Some(route) = ROUTES
            .iter()
            .find(|route| route.key == entry.route_key.as_str())
         {
            // Older versions used the `metrics` key for POST /metrics/v2.
            // Accept those entries so otherwise valid saved history survives
            // the update. New entries use the dedicated `metricsV2` key.
            let legacy_metrics_v2 = entry.route_key == "metrics"
               && entry.method == "POST"
               && entry.path == "/metrics/v2"
               && entry.title == "Client metrics";

            let matches_current_route = entry.method == method_name(route.method)
               && entry.path == route.path
               && entry.title == route.title;

            matches_current_route || legacy_metrics_v2
         } else {
            false
         };

         if !valid_route_entry {
            return false;
         }

         let count = history_counts
            .entry(entry.route_key.clone())
            .or_insert(0);

         *count = (*count).saturating_add(1);
      }

      // Every retained history entry must be backed by an aggregate counter.
      // The aggregate may be larger because the detailed history is capped.
      for (key, history_count) in &history_counts {
         if self.route_counts.get(key).copied().unwrap_or(0) < *history_count {
            return false;
         }
      }

      true
   }

   /// Removes the obsolete game-catalogue data from a previously saved statistics snapshot.
   ///
   /// The old aggregate count is subtracted from total_blocked, and its detailed history entries are discarded. This prevents old catalogue requests from appearing as blocked telemetry in the new report.
   ///
   /// Returns true if the snapshot contained legacy data and was changed.
   fn remove_legacy_game_detection_data(&mut self) -> bool {
      let legacy_count = self.route_counts.remove(LEGACY_GAME_DETECTION_KEY);
      let previous_history_len = self.history.len();

      self.history
         .retain(|entry| entry.route_key != LEGACY_GAME_DETECTION_KEY);

      if let Some(count) = legacy_count {
         self.total_blocked = self.total_blocked.saturating_sub(count);
      }

      legacy_count.is_some() || self.history.len() != previous_history_len
   }
}

struct ReportPage {
   _root: Node,
   _actions: Node,
   _copy_button: Node,
   _refresh_button: Node,
   _scroll: Node,
   report_text: Node,
   _mounted: Mounted,
}

thread_local! {
   static STATISTICS: RefCell<Statistics> = RefCell::new(Statistics::fresh());
   static INTERCEPTORS: RefCell<Vec<Interceptor>> = const { RefCell::new(Vec::new()) };
   static REPORT_PAGE: RefCell<Option<ReportPage>> = const { RefCell::new(None) };

   // False means writes are suspended because the previous load or write failed. This prevents later traffic from silently overwriting recoverable saved data. An explicit successful reset or snapshot write clears it.
   static PERSISTENCE_READY: Cell<bool> = const { Cell::new(false) };
   static PERSISTENCE_PROBLEM: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn set_persistence_state(ready: bool, problem: Option<String>) {
   PERSISTENCE_READY.with(|state| state.set(ready));
   PERSISTENCE_PROBLEM.with_borrow_mut(|current| *current = problem);
}

fn persistence_ready() -> bool {
   PERSISTENCE_READY.with(|state| state.get())
}

fn persistence_problem() -> Option<String> {
   PERSISTENCE_PROBLEM.with_borrow(|problem| problem.clone())
}

fn route_for_tag(tag: Hook) -> Option<RouteInfo> {
   match tag {
      Hook::Science => Some(ROUTES[0]),
      Hook::MetricsV2 => Some(ROUTES[1]),
      Hook::Metrics => Some(ROUTES[2]),
      Hook::Track => Some(ROUTES[3]),
      Hook::Telemetry => Some(ROUTES[4]),
      Hook::Analytics => Some(ROUTES[5]),
      Hook::ReportPage | Hook::ReportCopy | Hook::ReportRefresh => None,
   }
}

fn method_name(method: Method) -> &'static str {
   match method {
      Method::Get => "GET",
      Method::Post => "POST",
      Method::Put => "PUT",
      Method::Patch => "PATCH",
      Method::Delete => "DELETE",
   }
}

fn bare_path(path: &str) -> &str {
   path.split(['?', '#']).next().unwrap_or(path)
}

fn same_method(left: Method, right: Method) -> bool {
   matches!(
      (left, right),
      (Method::Get, Method::Get)
         | (Method::Post, Method::Post)
         | (Method::Put, Method::Put)
         | (Method::Patch, Method::Patch)
         | (Method::Delete, Method::Delete)
   )
}

fn request_matches(route: RouteInfo, request: &Request) -> bool {
   if !same_method(route.method, request.method) {
      return false;
   }

   let path = bare_path(&request.path);

   path == route.path
      || path
         .strip_suffix('/')
         .is_some_and(|trimmed| trimmed == route.path)
}

fn should_block(options: Options, route: RouteInfo) -> bool {
   options.block_all_telemetry
      && !(options.allow_badge_telemetry && route.badge_related)
}

fn body_size(body: &Body) -> u64 {
   body.text().map_or(0, |text| text.len() as u64)
}

fn format_size(bytes: u64) -> String {
   if bytes < 1024 {
      format!("{bytes} B")
   } else if bytes < 1024 * 1024 {
      format!("{:.1} KB", bytes as f64 / 1024.0)
   } else if bytes < 1024 * 1024 * 1024 {
      format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
   } else {
      format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
   }
}

/// Formats the host's Unix-millisecond timestamp as an unambiguous UTC time.
fn format_timestamp(timestamp_ms: u64) -> String {
   let total_seconds = timestamp_ms / 1_000;
   let days = (total_seconds / 86_400) as i64;
   let seconds_in_day = total_seconds % 86_400;

   // Civil date from days since the Unix epoch (Gregorian calendar).
   let z = days + 719_468;
   let era = if z >= 0 {
      z
   } else {
      z - 146_096
   } / 146_097;

   let day_of_era = z - era * 146_097;

   let year_of_era = (day_of_era
      - day_of_era / 1_460
      + day_of_era / 36_524
      - day_of_era / 146_096)
      / 365;

   let mut year = year_of_era + era * 400;

   let day_of_year = day_of_era
      - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);

   let month_prime = (5 * day_of_year + 2) / 153;
   let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
   let month = month_prime + if month_prime < 10 { 3 } else { -9 };

   year += i64::from(month <= 2);

   let hour = seconds_in_day / 3_600;
   let minute = (seconds_in_day % 3_600) / 60;
   let second = seconds_in_day % 60;

   format!(
      "{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02} UTC"
   )
}

fn record_block(route: RouteInfo, bytes: u64, options: Options) -> u64 {
   let timestamp_ms = now();

   let entry = BlockedRequest {
      timestamp_ms,
      method: method_name(route.method).to_owned(),
      path: route.path.to_owned(),
      route_key: route.key.to_owned(),
      title: route.title.to_owned(),
      body_bytes: bytes,
   };

   STATISTICS.with_borrow_mut(|stats| {
      stats.total_blocked = stats.total_blocked.saturating_add(1);

      let count = stats
         .route_counts
         .entry(route.key.to_owned())
         .or_insert(0);

      *count = count.saturating_add(1);

      stats.history.push(entry);

      if stats.history.len() > MAX_HISTORY_ENTRIES {
         let excess = stats.history.len() - MAX_HISTORY_ENTRIES;
         stats.history.drain(0..excess);
      }
   });

   if options.keep_statistics {
      save_statistics_if_ready();
   }

   timestamp_ms
}

/// Writes the current in-memory snapshot and reports immediate storage errors to the caller. Normal request recording uses this only while persistence is ready; the reset action intentionally writes an empty snapshot instead.
fn write_statistics_snapshot() -> Result<(), String> {
   let json = STATISTICS.with_borrow(|stats| stats.to_json());

   match storage::set(STATS_KEY, &json) {
      Ok(()) => {
         set_persistence_state(true, None);
         Ok(())
      },
      Err(error) => {
         let message = format!(
            "saving blocked-request statistics failed: {}",
            error.name()
         );

         set_persistence_state(false, Some(message.clone()));
         Err(message)
      },
   }
}

/// Stores an empty snapshot as a reset marker. The WIT `storage::delete` function returns no result, so it cannot be used to verify a durable delete.
/// `storage::set` is used instead because it returns StorageError and lets the plugin report an immediate failure rather than claiming that old history was removed when it may still be present on disk.
fn write_empty_statistics_snapshot() -> Result<(), String> {
   let json = Statistics::fresh().to_json();

   match storage::set(STATS_KEY, &json) {
      Ok(()) => {
         set_persistence_state(true, None);
         Ok(())
      },
      Err(error) => {
         let message = format!(
            "saving the empty reset snapshot failed: {}",
            error.name()
         );

         set_persistence_state(false, Some(message.clone()));
         Err(message)
      },
   }
}

/// Normal event writes stop after a storage failure. This avoids overwriting a possibly recoverable old snapshot on every subsequent telemetry request.
fn save_statistics_if_ready() {
   if !persistence_ready() {
      return;
   }

   if let Err(error) = write_statistics_snapshot() {
      write(Level::Warn, &format!("no-telemetry: {error}"));
   }
}

fn load_statistics(options: Options) {
   STATISTICS.with_borrow_mut(|stats| *stats = Statistics::fresh());

   if !options.keep_statistics {
      // Do not load an older snapshot while persistence is disabled. A later explicit opt-in writes this fresh session over the old snapshot.
      set_persistence_state(true, None);
      return;
   }

   match storage::get(STATS_KEY) {
      None => {
         // `storage::get` also returns None when the host cannot read its storage file. Write a fresh baseline so immediate storage errors surface before the report claims persistence is available.
         if let Err(error) = write_statistics_snapshot() {
            write(Level::Warn, &format!("no-telemetry: {error}"));

            toast(&format!(
               "No Telemetry: could not initialize saved statistics ({error}). Persistence is suspended."
            ));
         }
      },

      Some(json) => match Statistics::parse(&json) {
         Some(mut loaded) if loaded.is_valid() => {
            // Migrate old snapshots before adding the current route counters.
            // The retired gameDetection counter and its history must not be included in new reports or future saved statistics.
            let migrated = loaded.remove_legacy_game_detection_data();

            loaded.ensure_routes();

            STATISTICS.with_borrow_mut(|stats| *stats = loaded);
            set_persistence_state(true, None);

            // Persist the cleaned snapshot immediately. If Phoenix rejects this write, the in-memory data remains migrated, and the old snapshot will be migrated again on the next launch.
            if migrated {
               if let Err(error) = write_statistics_snapshot() {
                  write(Level::Warn, &format!("no-telemetry: {error}"));

                  toast(&format!(
                     "No Telemetry: old game-catalogue statistics were removed from the current session, but the migrated snapshot could not be saved ({error}). The old saved snapshot may be migrated again on the next start."
                  ));
               }
            }
         },

         _ => {
            // Keep the invalid on-disk value untouched. Automatic event writes remain suspended until the user explicitly resets statistics.
            let message = "saved statistics are invalid; the existing snapshot was preserved and will not be overwritten. Use Reset Statistics to intentionally replace it.".to_owned();

            set_persistence_state(false, Some(message.clone()));

            write(Level::Warn, &format!("no-telemetry: {message}"));
            toast(&format!("No Telemetry: {message}"));
         },
      },
   }
}

/// Clears memory first, then verifies that Phoenix accepted an empty snapshot before reporting success. `storage::delete` has no result in the current WIT API, so reset deliberately uses `storage::set` rather than an unverifiable delete. 
/// If this save fails, the old on-disk history may return after restart.
fn reset_statistics() -> Result<String, String> {
   STATISTICS.with_borrow_mut(|stats| *stats = Statistics::fresh());

   match write_empty_statistics_snapshot() {
      Ok(()) => Ok(
         "History and counters reset; Phoenix accepted the empty statistics snapshot."
            .to_owned(),
      ),

      Err(error) => Err(format!(
         "Reset is only in memory. Phoenix did not accept the empty statistics snapshot ({error}). The previous saved history may return after restart; automatic persistence is suspended until a successful reset or save."
      )),
   }
}

fn current_route_action(options: Options, route: RouteInfo) -> &'static str {
   if !options.block_all_telemetry {
      "Allowed — telemetry protection is disabled"
   } else if options.allow_badge_telemetry && route.badge_related {
      "Allowed — /science badge-compatibility exception"
   } else {
      "Blocked — telemetry protection is enabled"
   }
}

fn build_report() -> String {
   let stats = STATISTICS.with_borrow(|current| current.clone());
   let options = Options::load();

   let oldest_omitted = stats
      .total_blocked
      .saturating_sub(stats.history.len() as u64);

   let persistence_status = if !options.keep_statistics {
      "OFF — session only"
   } else if persistence_ready() {
      "ON — saved locally"
   } else {
      "ON — SUSPENDED because a storage operation or validation failed"
   };

   let mut report = format!(
      "NO TELEMETRY — DETAILED REPORT\n\
       Generated: {}\n\
       Statistics started: {}\n\
       Protection: {}\n\
       Badge compatibility: {}\n\
       Notifications: {}\n\
       Persistence: {}\n\
       \nSUMMARY\n\
       Total blocked requests: {}\n\
       History entries retained: {} / {}\n\
       Older events no longer in detailed history: {}\n\
       \nENDPOINT STATISTICS\n",
      format_timestamp(now()),
      format_timestamp(stats.started_at_ms),
      if options.block_all_telemetry { "ON" } else { "OFF" },
      if options.allow_badge_telemetry {
         "ON — POST /science is allowed"
      } else {
         "OFF"
      },
      if options.notify_blocked_requests {
         "ON"
      } else {
         "OFF"
      },
      persistence_status,
      stats.total_blocked,
      stats.history.len(),
      MAX_HISTORY_ENTRIES,
      oldest_omitted,
   );

   if let Some(problem) = persistence_problem() {
      report.push_str(&format!(
         "\nPERSISTENCE WARNING\n{problem}\n"
      ));
   }

   for route in ROUTES {
      let count = stats
         .route_counts
         .get(route.key)
         .copied()
         .unwrap_or(0);

      report.push_str(&format!(
         "\n{} {} — {}\nBlocked total: {}\nCurrent rule: {}\n",
         method_name(route.method),
         route.path,
         route.title,
         count,
         current_route_action(options, route),
      ));
   }

   report.push_str("\nBLOCKED REQUEST HISTORY (newest first)\n");

   if stats.history.is_empty() {
      report.push_str("No telemetry requests have been blocked yet.\n");
   } else {
      for (index, entry) in stats.history.iter().rev().enumerate() {
         report.push_str(&format!(
            "\n#{:04} | {}\n{} {} — {}\nPayload size: {}\nAction: DROPPED before transmission\n",
            index + 1,
            format_timestamp(entry.timestamp_ms),
            entry.method,
            entry.path,
            entry.title,
            format_size(entry.body_bytes),
         ));
      }
   }

   report.push_str(
      "\nPRIVACY AND COVERAGE\n\
       The history stores only fixed endpoint names, method, timestamp and readable payload size. It does not store request bodies, query strings, dynamic paths, headers, cookies or tokens. The detailed history keeps the latest 1,000 blocked requests; aggregate counters continue increasing. This is a targeted REST API filter, not a complete network firewall, and does not cover every WebSocket/gateway event, native diagnostic, crash report or other network destination.\n\
       GET /applications/detectable is not intercepted. It provides Discord's game-detection catalogue to the client and is not a report of the user's current gaming activity.\n\
       \nBADGE COMPATIBILITY\n\
       The compatibility option allows POST /science only. This is a broad analytics endpoint, not a documented dedicated Game Time / Game Variety reporting endpoint. Allowing it may also permit unrelated analytics and is not guaranteed to enable badge progression.\n",
   );

   report
}

fn open_report_page() -> Result<(), String> {
   // Replacing the held page drops the previous mounted page and its nodes.
   REPORT_PAGE.with_borrow_mut(|page| *page = None);

   let root = Node::create(
      Hook::ReportPage.into(),
      &Component::Column(Stack {
         gap: Space::Md,
         align: Align::Stretch,
         wrap: false,
      }),
   )
   .map_err(|error| error.name().to_owned())?;

   let actions = Node::create(
      Hook::ReportPage.into(),
      &Component::Row(Stack {
         gap: Space::Sm,
         align: Align::Center,
         wrap: true,
      }),
   )
   .map_err(|error| error.name().to_owned())?;

   let copy_button = Node::create(
      Hook::ReportCopy.into(),
      &Component::Button(Button {
         label: "Copy history".to_owned(),
         icon: None,
         style: ButtonStyle::Primary,
         active: false,
         disabled: false,
      }),
   )
   .map_err(|error| error.name().to_owned())?;

   let refresh_button = Node::create(
      Hook::ReportRefresh.into(),
      &Component::Button(Button {
         label: "Refresh report".to_owned(),
         icon: None,
         style: ButtonStyle::Secondary,
         active: false,
         disabled: false,
      }),
   )
   .map_err(|error| error.name().to_owned())?;

   let scroll = Node::create(
      Hook::ReportPage.into(),
      &Component::Scroll(Scroll {
         max_height: Some(760),
         columns: 1,
      }),
   )
   .map_err(|error| error.name().to_owned())?;

   let report_text = Node::create(
      Hook::ReportPage.into(),
      &Component::Text(Text {
         value: build_report(),
         style: TextStyle::Code,
         color: None,
      }),
   )
   .map_err(|error| error.name().to_owned())?;

   actions.insert(&copy_button, None);
   actions.insert(&refresh_button, None);
   scroll.insert(&report_text, None);

   root.insert(&actions, None);
   root.insert(&scroll, None);

   let mounted = open_page("No Telemetry — Detailed Report", &root)
      .map_err(|error| error.name().to_owned())?;

   REPORT_PAGE.with_borrow_mut(|page| {
      *page = Some(ReportPage {
         _root: root,
         _actions: actions,
         _copy_button: copy_button,
         _refresh_button: refresh_button,
         _scroll: scroll,
         report_text,
         _mounted: mounted,
      });
   });

   Ok(())
}

fn refresh_report_page() {
   let component = Component::Text(Text {
      value: build_report(),
      style: TextStyle::Code,
      color: None,
   });

   REPORT_PAGE.with_borrow(|page| {
      if let Some(page) = page {
         let _ = page.report_text.update(&component);
      }
   });
}

fn notify_blocked(route: RouteInfo, payload_bytes: u64) {
   toast(&format!(
      "No Telemetry — REQUEST BLOCKED\n{} {}\n{}\nTime: {}\nPayload size: {}\nAction: dropped before transmission",
      method_name(route.method),
      route.path,
      route.title,
      format_timestamp(now()),
      format_size(payload_bytes),
   ));
}

fn register_route(route: RouteInfo) -> Interceptor {
   let filter = Route {
      method: Some(route.method),
      endpoint: Endpoint::Path(Pattern {
         prefix: route.path.to_owned(),
         suffix: None,
      }),
   };

   intercept_requests(route.tag.into(), &filter)
}

/// Register one /metrics prefix candidate and route the exact /metrics/v2 and /metrics paths in the handler. /metrics/v2 is tested first so it cannot be mistaken for the legacy /metrics path.
fn register_metrics_prefix() -> Interceptor {
   let filter = Route {
      method: Some(Method::Post),
      endpoint: Endpoint::Path(Pattern {
         prefix: "/metrics".to_owned(),
         suffix: None,
      }),
   };

   intercept_requests(Hook::MetricsV2.into(), &filter)
}

fn handle_request(
   route: RouteInfo,
   request: Request,
   body: &Body,
) -> RequestVerdict {
   if !request_matches(route, &request) {
      return RequestVerdict::Keep;
   }

   let options = Options::load();

   if !should_block(options, route) {
      return RequestVerdict::Keep;
   }

   let bytes = body_size(body);

   record_block(route, bytes, options);

   if options.notify_blocked_requests {
      // The deferred callback displays the toast outside the synchronous network hook.
      defer(route.tag.into(), bytes);
   }

   RequestVerdict::Drop
}

fn handle_metrics_request(
   request: Request,
   body: &Body,
) -> RequestVerdict {
   // The interceptor's prefix is /metrics, but only these two exact routes are intentionally covered. Match v2 first to preserve the original protection.
   let route = if request_matches(ROUTES[1], &request) {
      Some(ROUTES[1])
   } else if request_matches(ROUTES[2], &request) {
      Some(ROUTES[2])
   } else {
      None
   };

   match route {
      Some(route) => handle_request(route, request, body),
      None => RequestVerdict::Keep,
   }
}

fn handle_persistence_setting_change(options: Options) {
   if options.keep_statistics {
      if !persistence_ready() {
         let problem = persistence_problem().unwrap_or_else(|| {
            "the previous storage operation failed".to_owned()
         });

         toast(&format!(
            "No Telemetry: persistence was not enabled because saved data is not safe to overwrite ({problem}). Use Reset Statistics to intentionally replace it."
         ));

         return;
      }

      match write_statistics_snapshot() {
         Ok(()) => toast(
            "No Telemetry: persistence enabled; current history was accepted by Phoenix storage",
         ),

         Err(error) => {
            write(Level::Warn, &format!("no-telemetry: {error}"));

            toast(&format!(
               "No Telemetry: could not save statistics ({error})"
            ));
         },
      }
   } else {
      // Clear any previously persisted history by saving a known-empty snapshot. `storage::delete` returns no result in the Rust WIT API, so it cannot provide the error handling needed for this operation.
      match write_empty_statistics_snapshot() {
         Ok(()) => toast(
            "No Telemetry: persistence disabled; the empty snapshot was accepted by Phoenix storage",
         ),

         Err(error) => {
            write(Level::Warn, &format!("no-telemetry: {error}"));

            toast(&format!(
               "No Telemetry: persistence disabled, but saved history could not be cleared ({error}); it may return after restart"
            ));
         },
      }
   }
}

struct NoTelemetry;

#[sunbird_sdk::plugin(
   tags: Hook,
   grants: [discord_write],
   description: "Blocks monitored Discord telemetry by default and records a local request history",
   version: "1.5.1",
   author: "Toxin.Zero, Fluxenite",
)]
impl Plugin for NoTelemetry {
   async fn init() -> Result<(), String> {
      define_settings();

      let options = Options::load();
      load_statistics(options);

      // Register individual telemetry routes, excluding both metrics entries.
      // Those two routes share one /metrics prefix interceptor.
      //
      // /applications/detectable is intentionally not registered.
      let mut interceptors: Vec<Interceptor> = ROUTES
         .iter()
         .copied()
         .filter(|route| route.key != "metricsV2" && route.key != "metrics")
         .map(register_route)
         .collect();

      interceptors.push(register_metrics_prefix());

      INTERCEPTORS.with_borrow_mut(|slot| *slot = interceptors);

      Ok(())
   }

   fn discord_request(
      tag: Hook,
      request: Request,
      body: &Body,
   ) -> RequestVerdict {
      if matches!(tag, Hook::MetricsV2) {
         return handle_metrics_request(request, body);
      }

      let Some(route) = route_for_tag(tag) else {
         return RequestVerdict::Keep;
      };

      handle_request(route, request, body)
   }

   async fn deferred(tag: Hook, payload_bytes: u64) {
      if let Some(route) = route_for_tag(tag) {
         notify_blocked(route, payload_bytes);
      }
   }

   async fn setting_changed(key: String, _value: SettingValue) {
      if key == SETTING_KEEP_STATS {
         handle_persistence_setting_change(Options::load());
         refresh_report_page();
      }
   }

   async fn setting_pressed(key: String) {
      match key.as_str() {
         SETTING_SHOW_REPORT => {
            match open_report_page() {
               Ok(()) => toast("No Telemetry: detailed report opened"),

               Err(error) => toast(&format!(
                  "No Telemetry: could not open report ({error})"
               )),
            }
         },

         SETTING_RESET_STATS => {
            match reset_statistics() {
               Ok(message) => {
                  toast(&format!("No Telemetry: {message}"));
               },

               Err(error) => {
                  write(
                     Level::Error,
                     &format!("no-telemetry: reset incomplete: {error}"),
                  );

                  toast(&format!(
                     "No Telemetry: RESET INCOMPLETE — {error}"
                  ));
               },
            }

            refresh_report_page();
         },

         _ => {},
      }
   }

   async fn ui_event(tag: Hook, event: Event, _place: Place) {
      match (tag, event) {
         (Hook::ReportCopy, Event::Press) => {
            copy(&build_report());
            toast("No Telemetry: detailed history copied to clipboard");
         },

         (Hook::ReportRefresh, Event::Press) => {
            refresh_report_page();
            toast("No Telemetry: report refreshed");
         },

         (Hook::ReportPage, Event::Dismissed) => {
            REPORT_PAGE.with_borrow_mut(|page| *page = None);
         },

         _ => {},
      }
   }
}
