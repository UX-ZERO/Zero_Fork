use std::{
   cell::RefCell,
   collections::HashSet,
};

use exports::sunbird::plugin::ui_handler::Event;
use sunbird::plugin::{
   discord::get as discord_get,
   host::{
      current_user,
      now,
      sleep,
   },
   json::Value,
   log::{
      Level,
      write,
   },
   settings::{
      Kind as SettingKind,
      Spec as SettingSpec,
      define as define_settings,
   },
   storage,
   types::Icon,
   ui::{
      Align,
      Button,
      ButtonStyle,
      Component,
      Mounted,
      Node,
      Space,
      Stack,
      Text,
      TextStyle,
      copy,
      mount,
      open_page,
      open_url,
      toast,
   },
};
use sunbird_sdk::{
   Slot,
};

const PLUGIN_NAME: &str = "MissMeNot";
const PLUGIN_VERSION: &str = "1.1.2";
const DEVELOPER: &str = "@toxin.zero - User ID: 328064462412316676";
const STORAGE_BACKUP: &str = "latestBackup";
const SERVER_LOOKUP_URL: &str = "https://discorder.tools/discord-server-id-lookup/";

const PAGE_SIZE: usize = 200;
const MAX_GUILD_PAGES: usize = 20;
const GIF_SETTINGS_PATH: &str = "/users/@me/settings-proto/2";

#[derive(Clone, Copy, PartialEq, Eq, sunbird_sdk::Tag)]
enum Hook {
   Header,
   PageRoot,
   Scan,
   CopyJson,
   CopyTxt,
   ServerLookup,
}

#[derive(Clone, Debug, Default, sunbird_sdk::FromJson, sunbird_sdk::ToJson)]
struct Account {
   #[json(default)]
   id: String,
   #[json(default)]
   username: String,
   #[json(rename = "globalName", default)]
   global_name: Option<String>,
   #[json(default)]
   discriminator: Option<String>,
   #[json(default)]
   email: Option<String>,
   #[json(default)]
   verified: Option<bool>,
   #[json(rename = "mfaEnabled", default)]
   mfa_enabled: Option<bool>,
   #[json(rename = "accountCreatedAt", default)]
   account_created_at: Option<String>,
}

#[derive(Clone, Debug, Default, sunbird_sdk::FromJson, sunbird_sdk::ToJson)]
struct Server {
   #[json(default)]
   id: String,
   #[json(default)]
   name: String,
   #[json(default)]
   owner: bool,
}

#[derive(Clone, Debug, Default, sunbird_sdk::FromJson, sunbird_sdk::ToJson)]
struct Friend {
   #[json(default)]
   id: String,
   #[json(default)]
   username: String,
   #[json(rename = "globalName", default)]
   global_name: Option<String>,
   #[json(default)]
   discriminator: Option<String>,
   #[json(rename = "displayName", default)]
   display_name: String,
   #[json(rename = "profileUrl", default)]
   profile_url: String,
}

#[derive(Clone, Debug, Default, sunbird_sdk::FromJson, sunbird_sdk::ToJson)]
struct FavoriteGif {
   #[json(default)]
   url: String,
}

#[derive(Clone, Debug, Default, sunbird_sdk::FromJson, sunbird_sdk::ToJson)]
struct SectionStatus {
   #[json(default)]
   status: String,
   #[json(rename = "capturedAt", default)]
   captured_at: Option<String>,
   #[json(default)]
   message: Option<String>,
}

#[derive(Clone, Debug, Default, sunbird_sdk::FromJson, sunbird_sdk::ToJson)]
struct SectionStatuses {
   #[json(default)]
   servers: SectionStatus,
   #[json(default)]
   friends: SectionStatus,
   #[json(rename = "favoriteGifs", default)]
   favorite_gifs: SectionStatus,
}

#[derive(Clone, Debug, Default, sunbird_sdk::FromJson, sunbird_sdk::ToJson)]
struct Warnings {
   #[json(default)]
   servers: Option<String>,
   #[json(default)]
   friends: Option<String>,
   #[json(rename = "favoriteGifs", default)]
   favorite_gifs: Option<String>,
}

#[derive(Clone, Debug, Default, sunbird_sdk::FromJson, sunbird_sdk::ToJson)]
struct Backup {
   #[json(default)]
   format: String,
   #[json(rename = "schemaVersion", default)]
   schema_version: u32,
   #[json(rename = "pluginVersion", default)]
   plugin_version: String,
   #[json(default)]
   developer: String,
   #[json(rename = "exportedAt", default)]
   exported_at: String,
   #[json(default)]
   account: Account,
   #[json(default)]
   servers: Vec<Server>,
   #[json(default)]
   friends: Vec<Friend>,
   #[json(rename = "favoriteGifs", default)]
   favorite_gifs: Vec<FavoriteGif>,
   #[json(rename = "sectionStatus", default)]
   section_status: SectionStatuses,
   #[json(default)]
   warnings: Warnings,
   #[json(rename = "recoveryNotes", default)]
   recovery_notes: Vec<String>,
}

#[derive(Default)]
struct State {
   backup: Option<Backup>,
   busy: bool,
   notice: String,
}

struct Header {
   _mounted: Mounted,
   _node: Node,
}

struct Page {
   _mounted: Mounted,
   _root: Node,
}

thread_local! {
   static STATE: RefCell<State> = const { RefCell::new(State {
      backup: None,
      busy: false,
      notice: String::new(),
   }) };
   static HEADER: RefCell<Option<Header>> = const { RefCell::new(None) };
   static PAGE: RefCell<Option<Page>> = const { RefCell::new(None) };
}

// Discord API response structures. IDs deliberately remain strings so a Discord snowflake is never converted through a floating-point number.
#[derive(sunbird_sdk::FromJson)]
struct ApiUser {
   #[json(default)]
   id: String,
   #[json(default)]
   username: String,
   #[json(rename = "global_name", default)]
   global_name: Option<String>,
   #[json(default)]
   discriminator: Option<String>,
   #[json(default)]
   email: Option<String>,
   #[json(default)]
   verified: Option<bool>,
   #[json(rename = "mfa_enabled", default)]
   mfa_enabled: Option<bool>,
}

#[derive(sunbird_sdk::FromJson)]
struct ApiRelationshipUser {
   #[json(default)]
   id: String,
   #[json(default)]
   username: String,
   #[json(rename = "global_name", default)]
   global_name: Option<String>,
   #[json(default)]
   discriminator: Option<String>,
}

#[derive(sunbird_sdk::FromJson)]
struct ApiRelationship {
   #[json(rename = "type", default)]
   relationship_type: u64,
   #[json(default)]
   id: Option<String>,
   #[json(default)]
   user: Option<ApiRelationshipUser>,
}

#[derive(sunbird_sdk::FromJson)]
struct ApiGuild {
   #[json(default)]
   id: String,
   #[json(default)]
   name: String,
   #[json(default)]
   owner: bool,
}

fn clean_text(value: &str) -> String {
   value
      .chars()
      .map(|character| {
         if character == '\n' || character == '\r' || character == '\t' {
            ' '
         } else {
            character
         }
      })
      .collect::<String>()
      .split_whitespace()
      .collect::<Vec<_>>()
      .join(" ")
}

fn valid_snowflake(value: &str) -> bool {
   (15..=22).contains(&value.len()) && value.bytes().all(|byte| byte.is_ascii_digit())
}

fn valid_http_url(value: &str) -> bool {
   let lowered = value.to_ascii_lowercase();
   (lowered.starts_with("https://") || lowered.starts_with("http://"))
      && !value.chars().any(char::is_control)
}

fn account_created_at(id: &str) -> Option<String> {
   let snowflake = id.parse::<u128>().ok()?;
   let timestamp = 1_420_070_400_000u128.checked_add(snowflake >> 22)?;
   let timestamp = u64::try_from(timestamp).ok()?;
   Some(iso8601(timestamp))
}

fn iso8601(milliseconds: u64) -> String {
   let seconds = milliseconds / 1000;
   let days = seconds / 86_400;
   let remainder = seconds % 86_400;
   let hour = remainder / 3600;
   let minute = (remainder % 3600) / 60;
   let second = remainder % 60;
   let millis = milliseconds % 1000;
   let (year, month, day) = civil_from_days(days);
   format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
}

fn civil_from_days(days: u64) -> (u64, u64, u64) {
   let z = days + 719_468;
   let era = z / 146_097;
   let doe = z % 146_097;
   let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
   let mut year = yoe + era * 400;
   let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
   let mp = (5 * doy + 2) / 153;
   let day = doy - (153 * mp + 2) / 5 + 1;
   let month = if mp < 10 { mp + 3 } else { mp - 9 };
   if month <= 2 {
      year += 1;
   }
   (year, month, day)
}

fn normalize_backup(mut backup: Backup) -> Backup {
   backup.format = "MissMeNot account recovery backup".to_owned();
   backup.schema_version = 3;
   backup.plugin_version = PLUGIN_VERSION.to_owned();
   backup.developer = DEVELOPER.to_owned();

   if backup.exported_at.is_empty() {
      backup.exported_at = iso8601(now());
   }
   if backup.account.account_created_at.is_none() {
      backup.account.account_created_at = account_created_at(&backup.account.id);
   }

   backup.servers.retain(|server| valid_snowflake(&server.id));
   backup.friends.retain(|friend| valid_snowflake(&friend.id));
   backup.favorite_gifs.retain(|gif| valid_http_url(&gif.url));

   for friend in &mut backup.friends {
      friend.profile_url = format!("https://discord.com/users/{}", friend.id);
      if friend.display_name.is_empty() {
         friend.display_name = friend
            .global_name
            .as_deref()
            .filter(|name| !name.is_empty())
            .unwrap_or(&friend.username)
            .to_owned();
      }
   }

   backup.recovery_notes = recovery_notes();
   backup
}

fn recovery_notes() -> Vec<String> {
   vec![
      "Keep this backup outside Discord and outside the device running Phoenix.".to_owned(),
      "Use your Discord user ID and account email when contacting Discord Support about account access or a termination appeal.".to_owned(),
      "Server IDs identify the communities you belonged to; they do not grant access or membership by themselves.".to_owned(),
      format!(
         "To look up a server using its ID, try {SERVER_LOOKUP_URL}. A lookup cannot bypass private-server access requirements or bans."
      ),
      "Friends and server memberships cannot be restored automatically by this backup. Use the saved IDs and profile links as references.".to_owned(),
      "This backup does not contain passwords, session tokens or MFA recovery codes.".to_owned(),
   ]
}

fn show_notice(message: &str) {
   STATE.with_borrow_mut(|state| state.notice = message.to_owned());
   toast(message);
}

fn api_error(label: &str, status: u16, body: &str) -> String {
   let detail = Value::parse(body)
      .and_then(|value| value.get("message"))
      .and_then(|value| value.text())
      .map(|message| clean_text(&message))
      .filter(|message| !message.is_empty());

   if status == 429 {
      return format!(
         "{label}: Discord rate-limited the request (HTTP 429). Wait before scanning again."
      );
   }

   match detail {
      Some(detail) => format!("{label}: HTTP {status}: {detail}"),
      None => format!("{label}: HTTP {status}"),
   }
}

async fn discord_get_body(path: &str, label: &str) -> Result<String, String> {
   let response = discord_get(path.to_owned())
      .await
      .map_err(|error| format!("{label}: Discord request failed ({error:?})"))?;

   if !(200..300).contains(&response.status) {
      return Err(api_error(label, response.status, &response.body));
   }

   Ok(response.body)
}

async fn get_current_account() -> Result<Account, String> {
   let body = discord_get_body("/users/@me", "Current account lookup").await?;
   let user = ApiUser::parse(&body)
      .ok_or_else(|| "Discord returned an unexpected current-account response".to_owned())?;

   if !valid_snowflake(&user.id) {
      return Err("Discord did not return a valid account ID".to_owned());
   }

   let created_at = account_created_at(&user.id);
   Ok(Account {
      id: user.id,
      username: user.username,
      global_name: user.global_name,
      discriminator: user.discriminator,
      email: user.email,
      verified: user.verified,
      mfa_enabled: user.mfa_enabled,
      account_created_at: created_at,
   })
}

async fn get_friends() -> Result<Vec<Friend>, String> {
   let body = discord_get_body("/users/@me/relationships", "Friend list backup").await?;
   let relationships = Vec::<ApiRelationship>::parse(&body)
      .ok_or_else(|| "Discord returned an unexpected friends response".to_owned())?;

   let mut friends = Vec::new();
   let mut seen = HashSet::new();

   for relationship in relationships {
      // Discord relationship type 1 is a confirmed friend.
      if relationship.relationship_type != 1 {
         continue;
      }

      let user = relationship.user;
      let id = user
         .as_ref()
         .map(|user| user.id.clone())
         .filter(|id| valid_snowflake(id))
         .or(relationship.id)
         .filter(|id| valid_snowflake(id));

      let Some(id) = id else {
         continue;
      };
      if !seen.insert(id.clone()) {
         continue;
      }

      let username = user.as_ref().map_or_else(String::new, |user| user.username.clone());
      let global_name = user
         .as_ref()
         .and_then(|user| user.global_name.clone())
         .filter(|name| !name.is_empty());
      let discriminator = user
         .as_ref()
         .and_then(|user| user.discriminator.clone())
         .filter(|value| !value.is_empty());

      let display_name = global_name
         .as_deref()
         .filter(|name| !name.is_empty())
         .unwrap_or(&username)
         .to_owned();

      friends.push(Friend {
         profile_url: format!("https://discord.com/users/{id}"),
         id,
         username,
         global_name,
         discriminator,
         display_name,
      });
   }

   friends.sort_by(|left, right| {
      left.username
         .to_ascii_lowercase()
         .cmp(&right.username.to_ascii_lowercase())
         .then_with(|| left.id.cmp(&right.id))
   });

   Ok(friends)
}

async fn get_guilds() -> Result<(Vec<Server>, bool), String> {
   let mut servers = Vec::new();
   let mut seen = HashSet::new();
   let mut after = None::<String>;
   let mut truncated = false;

   for page in 0..MAX_GUILD_PAGES {
      if page > 0 {
         // Keep pagination requests spaced out instead of issuing a burst.
         sleep(250).await;
      }

      let mut path = format!("/users/@me/guilds?limit={PAGE_SIZE}");
      if let Some(after) = &after {
         path.push_str("&after=");
         path.push_str(after);
      }

      let body = discord_get_body(&path, "Server list backup").await?;
      let result = Vec::<ApiGuild>::parse(&body)
         .ok_or_else(|| "Discord returned an unexpected server list response".to_owned())?;

      let count = result.len();
      let next_after = result.last().map(|guild| guild.id.clone());

      for guild in result {
         if !valid_snowflake(&guild.id) || !seen.insert(guild.id.clone()) {
            continue;
         }

         servers.push(Server {
            id: guild.id,
            name: if guild.name.is_empty() {
               "Unknown server".to_owned()
            } else {
               clean_text(&guild.name)
            },
            owner: guild.owner,
         });
      }

      if count < PAGE_SIZE {
         break;
      }

      after = next_after.filter(|id| valid_snowflake(id));
      if after.is_none() {
         break;
      }

      if page == MAX_GUILD_PAGES - 1 {
         truncated = true;
      }
   }

   Ok((servers, truncated))
}

// Minimal base64 decoder so the protobuf parser does not add another crate dependency to the plugin.
fn decode_base64(input: &str) -> Result<Vec<u8>, String> {
   let mut bytes = Vec::with_capacity(input.len() * 3 / 4);
   let mut accumulator = 0u32;
   let mut bit_count = 0u32;

   for byte in input.bytes() {
      let value = match byte {
         b'A'..=b'Z' => Some(byte - b'A'),
         b'a'..=b'z' => Some(byte - b'a' + 26),
         b'0'..=b'9' => Some(byte - b'0' + 52),
         b'+' | b'-' => Some(62),
         b'/' | b'_' => Some(63),
         b'=' => break,
         b' ' | b'\n' | b'\r' | b'\t' => None,
         _ => return Err("Favorite GIF settings contained invalid base64 data".to_owned()),
      };

      if let Some(value) = value {
         accumulator = (accumulator << 6) | u32::from(value);
         bit_count += 6;

         if bit_count >= 8 {
            bit_count -= 8;
            bytes.push(((accumulator >> bit_count) & 0xff) as u8);
            accumulator &= (1u32 << bit_count) - 1;
         }
      }
   }
   if bytes.len() > 10 * 1024 * 1024 {
      return Err("Favorite GIF settings payload is unexpectedly large".to_owned());
   }

   Ok(bytes)
}

enum ProtoValue {
   Varint,
   Bytes(Vec<u8>),
   Fixed,
}

struct ProtoField {
   number: u64,
   value: ProtoValue,
}

fn read_varint(bytes: &[u8], offset: &mut usize) -> Result<u64, String> {
   let mut result = 0u64;
   let mut shift = 0u32;

   loop {
      let byte = *bytes
         .get(*offset)
         .ok_or_else(|| "Unexpected end of favorite GIF protobuf data".to_owned())?;
      *offset += 1;

      if shift == 63 && byte & 0x7e != 0 {
         return Err("Favorite GIF protobuf varint overflow".to_owned());
      }

      result |= u64::from(byte & 0x7f)
         .checked_shl(shift)
         .ok_or_else(|| "Favorite GIF protobuf varint overflow".to_owned())?;

      if byte & 0x80 == 0 {
         return Ok(result);
      }

      shift += 7;
      if shift >= 64 {
         return Err("Favorite GIF protobuf varint is too long".to_owned());
      }
   }
}

fn read_proto_fields(bytes: &[u8]) -> Result<Vec<ProtoField>, String> {
   let mut fields = Vec::new();
   let mut offset = 0usize;

   while offset < bytes.len() {
      let tag = read_varint(bytes, &mut offset)?;
      let number = tag >> 3;
      let wire = (tag & 7) as u8;

      if number == 0 {
         return Err("Favorite GIF protobuf contained an invalid field tag".to_owned());
      }

      let value = match wire {
         0 => {
            let _ = read_varint(bytes, &mut offset)?;
            ProtoValue::Varint
         },
         1 => {
            let end = offset.checked_add(8).ok_or("Invalid protobuf length")?;
            if end > bytes.len() {
               return Err("Truncated favorite GIF protobuf field".to_owned());
            }
            offset = end;
            ProtoValue::Fixed
         },
         2 => {
            let length = usize::try_from(read_varint(bytes, &mut offset)?)
               .map_err(|_| "Favorite GIF protobuf field is too large")?;
            let end = offset.checked_add(length).ok_or("Invalid protobuf length")?;
            if end > bytes.len() {
               return Err("Truncated favorite GIF protobuf field".to_owned());
            }
            let value = bytes[offset..end].to_vec();
            offset = end;
            ProtoValue::Bytes(value)
         },
         5 => {
            let end = offset.checked_add(4).ok_or("Invalid protobuf length")?;
            if end > bytes.len() {
               return Err("Truncated favorite GIF protobuf field".to_owned());
            }
            offset = end;
            ProtoValue::Fixed
         },
         _ => return Err(format!("Unsupported favorite GIF protobuf wire type {wire}")),
      };

      fields.push(ProtoField { number, value });
   }

   Ok(fields)
}

fn parse_favorite_gif_entry(bytes: &[u8]) -> Result<Option<FavoriteGif>, String> {
   let fields = read_proto_fields(bytes)?;

   // In Discord's FavoriteGIFs map entry, field 1 is the URL key and field 2 holds the media value. The URL key is all MissMeNot needs to preserve.
   for field in fields {
      if field.number == 1
         && let ProtoValue::Bytes(value) = field.value
      {
         let url = String::from_utf8(value)
            .map_err(|_| "Favorite GIF URL was not valid UTF-8".to_owned())?;
         if valid_http_url(&url) {
            return Ok(Some(FavoriteGif { url }));
         }
         return Ok(None);
      }
   }

   Ok(None)
}

fn parse_favorite_gifs_proto(encoded: &str) -> Result<Vec<FavoriteGif>, String> {
   let decoded = decode_base64(encoded)?;
   let root = read_proto_fields(&decoded)?;

   // FrecencyUserSettings.favorite_gifs is protobuf field 2.
   let Some(favorite_block) = root.into_iter().find_map(|field| {
      if field.number == 2 {
         if let ProtoValue::Bytes(bytes) = field.value {
            return Some(bytes);
         }
      }
      None
   }) else {
      return Ok(Vec::new());
   };

   let favorite_fields = read_proto_fields(&favorite_block)?;
   let mut gifs = Vec::new();
   let mut seen = HashSet::new();

   // FavoriteGIFs.gifs is field 1, encoded as protobuf map-entry messages.
   for field in favorite_fields {
      if field.number != 1 {
         continue;
      }

      if let ProtoValue::Bytes(entry) = field.value {
         if let Some(gif) = parse_favorite_gif_entry(&entry)? {
            if seen.insert(gif.url.clone()) {
               gifs.push(gif);
            }
         }
      }
   }

   Ok(gifs)
}

async fn get_favorite_gifs() -> Result<Vec<FavoriteGif>, String> {
   let body = discord_get_body(GIF_SETTINGS_PATH, "Favorite GIF backup").await?;
   let response = Value::parse(&body)
      .ok_or_else(|| "Discord returned invalid favorite-GIF settings JSON".to_owned())?;
   let settings = response
      .get("settings")
      .and_then(|value| value.text())
      .ok_or_else(|| "Discord did not return the favorite-GIF settings payload".to_owned())?;

   parse_favorite_gifs_proto(&settings)
}

fn section_status(status: &str, captured_at: Option<String>, message: Option<String>) -> SectionStatus {
   SectionStatus {
      status: status.to_owned(),
      captured_at,
      message,
   }
}

fn retained_status(
   previous: Option<&Backup>,
   old_status: Option<&SectionStatus>,
) -> SectionStatus {
   let Some(previous) = previous else {
      return section_status(
         "unavailable",
         None,
         Some("No previous successful data was available for this section.".to_owned()),
      );
   };

   if old_status.is_some_and(|status| status.status == "unavailable") {
      return section_status(
         "unavailable",
         old_status.and_then(|status| status.captured_at.clone()),
         Some(
            "The latest scan failed and this section had no earlier successful capture to retain."
               .to_owned(),
         ),
      );
   }

   section_status(
      "retained",
      old_status
         .and_then(|status| status.captured_at.clone())
         .or_else(|| Some(previous.exported_at.clone())),
      Some(
         "The latest scan could not refresh this section. Data from the previous successful backup was retained."
            .to_owned(),
      ),
   )
}

fn previous_for_account(backup: Option<&Backup>, account_id: &str) -> Option<&Backup> {
   backup.filter(|previous| previous.account.id == account_id)
}

fn backup_saved(backup: &Backup) -> Result<(), String> {
   storage::set(STORAGE_BACKUP, &backup.to_json())
      .map_err(|error| format!("Could not save the backup to Phoenix storage: {error:?}"))
}

async fn scan_account() {
   let started_user = current_user();

   let can_start = STATE.with_borrow_mut(|state| {
      if state.busy {
         false
      } else {
         state.busy = true;
         true
      }
   });

   if !can_start {
      show_notice("A MissMeNot backup is already running. Please wait for it to finish.");
      return;
   }

   show_notice("Starting backup: identifying the signed-in Discord account...");

   let result = scan_account_inner(started_user).await;

   match result {
      Ok(backup) => {
         let servers = backup.servers.len();
         let friends = backup.friends.len();
         let gifs = backup.favorite_gifs.len();
         let warning_count = [
            backup.warnings.servers.is_some(),
            backup.warnings.friends.is_some(),
            backup.warnings.favorite_gifs.is_some(),
         ]
         .into_iter()
         .filter(|warning| *warning)
         .count();

         match backup_saved(&backup) {
            Ok(()) => {
               STATE.with_borrow_mut(|state| state.backup = Some(backup));
               if warning_count > 0 {
                  show_notice(&format!(
                     "Backup saved with {warning_count} section warning(s): {servers} servers, {friends} friends and {gifs} favorite GIF links. Check the saved section status before exporting."
                  ));
               } else {
                  show_notice(&format!(
                     "Backup complete: {servers} servers, {friends} friends and {gifs} favorite GIF links saved."
                  ));
               }
            },
            Err(error) => {
               write(Level::Error, &format!("{PLUGIN_NAME}: {error}"));
               show_notice(&error);
            },
         }
      },
      Err(error) => {
         write(Level::Warn, &format!("{PLUGIN_NAME} backup: {error}"));
         show_notice(&format!("Backup failed: {error}"));
      },
   }

   STATE.with_borrow_mut(|state| state.busy = false);

   let page_is_open = PAGE.with_borrow(|page| page.is_some());
   if page_is_open {
      if let Err(error) = render_main_page() {
         write(Level::Warn, &format!("{PLUGIN_NAME}: refreshing backup page: {error}"));
      }
   }
}

async fn scan_account_inner(started_user: Option<u64>) -> Result<Backup, String> {
   let account = get_current_account().await?;

   if let Some(started_user) = started_user {
      if account.id != started_user.to_string() {
         return Err("The active Discord account changed while the backup was starting. Run the scan again.".to_owned());
      }
   }

   let expected_user = started_user.or_else(|| account.id.parse::<u64>().ok());

   let previous = STATE.with_borrow(|state| {
      state.backup.clone().filter(|backup| backup.account.id == account.id)
   });

   let captured_at = iso8601(now());

   show_notice("Step 1/3: reading your server names and IDs...");
   let (servers, servers_status, servers_warning) = match get_guilds().await {
      Ok((servers, truncated)) => {
         if truncated {
            let warning = format!(
               "Server pagination reached the safety cap of {} records; the list may be incomplete.",
               MAX_GUILD_PAGES * PAGE_SIZE
            );
            (
               servers,
               section_status("partial", Some(captured_at.clone()), Some(warning.clone())),
               Some(warning),
            )
         } else {
            (
               servers,
               section_status("updated", Some(captured_at.clone()), None),
               None,
            )
         }
      },
      Err(error) => {
         let old_servers = previous.as_ref().map_or_else(Vec::new, |backup| backup.servers.clone());
         let status = retained_status(
            previous.as_ref(),
            previous.as_ref().map(|backup| &backup.section_status.servers),
         );
         (old_servers, status, Some(error))
      },
   };

   show_notice("Step 2/3: reading your friends and user IDs...");
   let (friends, friends_status, friends_warning) = match get_friends().await {
      Ok(friends) => (
         friends,
         section_status("updated", Some(captured_at.clone()), None),
         None,
      ),
      Err(error) => {
         let old_friends = previous.as_ref().map_or_else(Vec::new, |backup| backup.friends.clone());
         let status = retained_status(
            previous.as_ref(),
            previous.as_ref().map(|backup| &backup.section_status.friends),
         );
         (old_friends, status, Some(error))
      },
   };

   show_notice("Step 3/3: reading your favorite GIF links...");
   let (favorite_gifs, gifs_status, gifs_warning) = match get_favorite_gifs().await {
      Ok(gifs) => (
         gifs,
         section_status("updated", Some(captured_at.clone()), None),
         None,
      ),
      Err(error) => {
         let old_gifs = previous
            .as_ref()
            .map_or_else(Vec::new, |backup| backup.favorite_gifs.clone());
         let status = retained_status(
            previous.as_ref(),
            previous.as_ref().map(|backup| &backup.section_status.favorite_gifs),
         );
         (old_gifs, status, Some(error))
      },
   };

   if let Some(expected_user) = expected_user {
      if current_user().is_some_and(|active_user| active_user != expected_user) {
         return Err("The active Discord account changed during the scan. The mixed-account results were discarded.".to_owned());
      }
   }

   let backup = Backup {
      format: "MissMeNot account recovery backup".to_owned(),
      schema_version: 3,
      plugin_version: PLUGIN_VERSION.to_owned(),
      developer: DEVELOPER.to_owned(),
      exported_at: iso8601(now()),
      account,
      servers,
      friends,
      favorite_gifs,
      section_status: SectionStatuses {
         servers: servers_status,
         friends: friends_status,
         favorite_gifs: gifs_status,
      },
      warnings: Warnings {
         servers: servers_warning,
         friends: friends_warning,
         favorite_gifs: gifs_warning,
      },
      recovery_notes: recovery_notes(),
   };

   Ok(normalize_backup(backup))
}

fn export_json_text(backup: &Backup) -> String {
   let compact = backup.to_json();
   Value::parse(&compact).map_or(compact.clone(), |value| value.to_pretty_text())
}

fn status_description(name: &str, status: &SectionStatus) -> String {
   let captured = status.captured_at.as_deref().unwrap_or("not recorded");
   let mut line = format!(
      "{name}: {} (last successful capture: {captured})",
      if status.status.is_empty() { "unknown" } else { &status.status }
   );

   if let Some(message) = &status.message {
      line.push_str("\n  Note: ");
      line.push_str(&clean_text(message));
   }

   line
}

fn export_txt_text(backup: &Backup) -> String {
   let mut lines = Vec::new();

   lines.push("MISSMENOT — DISCORD ACCOUNT RECOVERY BACKUP".to_owned());
   lines.push(format!("Plugin version: {PLUGIN_VERSION}"));
   lines.push(format!("Developer: {DEVELOPER}"));
   lines.push(format!("Exported: {}", backup.exported_at));
   lines.push(format!("Schema version: {}", backup.schema_version));
   lines.push(String::new());

   lines.push("=== ACCOUNT IDENTIFIERS ===".to_owned());
   lines.push(format!("Discord user ID: {}", backup.account.id));
   lines.push(format!("Username: {}", nonempty(&backup.account.username)));
   lines.push(format!(
      "Global display name: {}",
      backup.account.global_name.as_deref().unwrap_or("not available")
   ));
   lines.push(format!(
      "Discriminator: {}",
      backup.account.discriminator.as_deref().unwrap_or("not applicable / not available")
   ));
   lines.push(format!(
      "Account email: {}",
      backup.account.email.as_deref().unwrap_or("not returned by Discord")
   ));
   lines.push(format!(
      "Account created (derived from user ID): {}",
      backup.account.account_created_at.as_deref().unwrap_or("not available")
   ));
   lines.push(format!(
      "Email verified: {}",
      option_bool(backup.account.verified)
   ));
   lines.push(format!(
      "MFA enabled: {}",
      option_bool(backup.account.mfa_enabled)
   ));
   lines.push(String::new());

   lines.push("=== SERVERS ===".to_owned());
   lines.push(format!("Total: {}", backup.servers.len()));
   lines.push(status_description("Server list", &backup.section_status.servers));
   for (index, server) in backup.servers.iter().enumerate() {
      lines.push(format!("{}. {}", index + 1, server.name));
      lines.push(format!("   Server ID: {}", server.id));
      lines.push(format!(
         "   Owner: {}",
         if server.owner { "yes" } else { "no / not returned" }
      ));
   }
   if backup.servers.is_empty() {
      lines.push("No server records available.".to_owned());
   }
   lines.push(String::new());

   lines.push("=== FRIENDS ===".to_owned());
   lines.push(format!("Total: {}", backup.friends.len()));
   lines.push(status_description("Friends list", &backup.section_status.friends));
   for (index, friend) in backup.friends.iter().enumerate() {
      lines.push(format!(
         "{}. {}",
         index + 1,
         nonempty(&friend.display_name)
      ));
      lines.push(format!("   Username: {}", nonempty(&friend.username)));
      lines.push(format!(
         "   Global name: {}",
         friend.global_name.as_deref().unwrap_or("not available")
      ));
      lines.push(format!(
         "   Discriminator: {}",
         friend.discriminator.as_deref().unwrap_or("not applicable / not available")
      ));
      lines.push(format!("   User ID: {}", friend.id));
      lines.push(format!("   Profile: {}", friend.profile_url));
   }
   if backup.friends.is_empty() {
      lines.push("No friend records available.".to_owned());
   }
   lines.push(String::new());

   lines.push("=== FAVORITE GIF LINKS ===".to_owned());
   lines.push(format!("Total: {}", backup.favorite_gifs.len()));
   lines.push(status_description(
      "Favorite GIF list",
      &backup.section_status.favorite_gifs,
   ));
   for (index, gif) in backup.favorite_gifs.iter().enumerate() {
      lines.push(format!("{}. {}", index + 1, gif.url));
   }
   if backup.favorite_gifs.is_empty() {
      lines.push("No favorite GIF records available.".to_owned());
   }
   lines.push(String::new());

   lines.push("=== BACKUP WARNINGS ===".to_owned());
   let warnings = [
      ("servers", backup.warnings.servers.as_deref()),
      ("friends", backup.warnings.friends.as_deref()),
      ("favoriteGifs", backup.warnings.favorite_gifs.as_deref()),
   ];
   let mut warning_count = 0usize;
   for (name, warning) in warnings {
      if let Some(warning) = warning {
         lines.push(format!("{name}: {}", clean_text(warning)));
         warning_count += 1;
      }
   }
   if warning_count == 0 {
      lines.push("No read errors were recorded during the latest scan.".to_owned());
   }
   lines.push(String::new());

   lines.push("=== SERVER ID LOOKUP ===".to_owned());
   lines.push("To look up a server using only its ID, try:".to_owned());
   lines.push(SERVER_LOOKUP_URL.to_owned());
   lines.push("A lookup result does not guarantee access to a private server or bypass a ban.".to_owned());
   lines.push(String::new());

   lines.push("=== RECOVERY NOTES ===".to_owned());
   for note in &backup.recovery_notes {
      lines.push(format!("- {note}"));
   }
   lines.push(String::new());
   lines.push(
      "SECURITY: This export contains account-identifying information. Store it privately. It does not contain passwords, session tokens or MFA recovery codes."
         .to_owned(),
   );

   lines.join("\n")
}

fn nonempty(value: &str) -> &str {
   if value.is_empty() {
      "not available"
   } else {
      value
   }
}

fn option_bool(value: Option<bool>) -> &'static str {
   match value {
      Some(true) => "yes",
      Some(false) => "no",
      None => "not returned",
   }
}

fn copy_json_backup() {
   let backup = STATE.with_borrow(|state| state.backup.clone());

   let Some(backup) = backup else {
      show_notice("Create a backup before exporting JSON.");
      return;
   };

   let contents = export_json_text(&backup);
   copy(&contents);
   show_notice("JSON backup copied to the clipboard. Paste it into a text editor and save it as MissMeNot-backup.json.");
}

fn copy_txt_backup() {
   let backup = STATE.with_borrow(|state| state.backup.clone());

   let Some(backup) = backup else {
      show_notice("Create a backup before exporting TXT.");
      return;
   };

   let contents = export_txt_text(&backup);
   copy(&contents);
   show_notice("Readable TXT backup copied to the clipboard. Paste it into a text editor and save it as MissMeNot-backup.txt.");
}

fn lookup_server_by_id() {
   match open_url(SERVER_LOOKUP_URL) {
      Ok(()) => toast("Opened Discorder.tools server ID lookup."),
      Err(_) => {
         copy(SERVER_LOOKUP_URL);
         toast("Could not open the link on this platform. The server ID lookup URL was copied instead.");
      },
   }
}

fn define_plugin_settings() {
   define_settings(&[
      SettingSpec {
         key: "serverIdLookup".to_owned(),
         title: "Rejoining a server with its ID".to_owned(),
         description: Some(
            format!(
               "MissMeNot saves server names and IDs, not Discord invitations. To look up a server using only its ID, it is suggested to use {SERVER_LOOKUP_URL}. A lookup cannot bypass private-server access requirements or bans."
            ),
         ),
         kind: SettingKind::Button(Some(Icon::Mana("BrowserLink".to_owned()))),
      },
   ]);
}

fn ui_stack(gap: Space, align: Align, wrap: bool) -> Stack {
   Stack { gap, align, wrap }
}

fn add_text(
   parent: &Node,
   value: &str,
   style: TextStyle,
   next_tag: &mut u32,
) -> Result<(), String> {
   let tag = *next_tag;
   *next_tag = (*next_tag).saturating_add(1);

   let node = Node::create(
      tag,
      &Component::Text(Text {
         value: value.to_owned(),
         style,
         color: None,
      }),
   )
   .map_err(|error| error.name().to_owned())?;

   parent.insert(&node, None);
   Ok(())
}

fn make_button(label: &str, hook: Hook, style: ButtonStyle) -> Result<Node, String> {
   Node::create(
      u32::from(hook),
      &Component::Button(Button {
         label: label.to_owned(),
         icon: None,
         style,
         active: false,
         disabled: false,
      }),
   )
   .map_err(|error| error.name().to_owned())
}

fn preview_servers(servers: &[Server]) -> String {
   let mut lines = Vec::new();

   for (index, server) in servers.iter().take(30).enumerate() {
      lines.push(format!("{}. {} — ID: {}", index + 1, server.name, server.id));
   }

   if servers.len() > 30 {
      lines.push(format!(
         "...and {} more. All server records are included in the exports.",
         servers.len() - 30
      ));
   }

   if lines.is_empty() {
      "No server records available.".to_owned()
   } else {
      lines.join("\n")
   }
}

fn preview_friends(friends: &[Friend]) -> String {
   let mut lines = Vec::new();

   for (index, friend) in friends.iter().take(30).enumerate() {
      lines.push(format!(
         "{}. {} — ID: {}",
         index + 1,
         nonempty(&friend.username),
         friend.id
      ));
   }

   if friends.len() > 30 {
      lines.push(format!(
         "...and {} more. All friend records are included in the exports.",
         friends.len() - 30
      ));
   }

   if lines.is_empty() {
      "No friend records available.".to_owned()
   } else {
      lines.join("\n")
   }
}

fn preview_gifs(gifs: &[FavoriteGif]) -> String {
   let mut lines = Vec::new();

   for (index, gif) in gifs.iter().take(15).enumerate() {
      lines.push(format!("{}. {}", index + 1, gif.url));
   }

   if gifs.len() > 15 {
      lines.push(format!(
         "...and {} more. All favorite GIF links are included in the exports.",
         gifs.len() - 15
      ));
   }

   if lines.is_empty() {
      "No favorite GIF records available.".to_owned()
   } else {
      lines.join("\n")
   }
}

fn render_main_page() -> Result<(), String> {
   // Replacing the page drops the previous Mounted handle before opening a new one.
   PAGE.set(None);

   let (backup, busy, notice) = STATE.with_borrow(|state| {
      (state.backup.clone(), state.busy, state.notice.clone())
   });

   let root = Node::create(
      u32::from(Hook::PageRoot),
      &Component::Column(ui_stack(Space::Md, Align::Stretch, false)),
   )
   .map_err(|error| error.name().to_owned())?;

   let mut next_tag = 1000u32;

   add_text(
      &root,
      "MissMeNot 1.1.2 by Toxin.Zero\n\nA portable Discord account-recovery reference. It preserves account identifiers, server IDs, friend IDs and favorite GIF links. It does not create, request or store Discord invitations.",
      TextStyle::Body,
      &mut next_tag,
   )?;

   add_text(&root, &notice, TextStyle::Muted, &mut next_tag)?;

   let actions = Node::create(
      100,
      &Component::Row(ui_stack(Space::Sm, Align::Center, true)),
   )
   .map_err(|error| error.name().to_owned())?;

   actions.insert(
      &make_button(
         if busy { "Backup running..." } else { "Scan account & save backup" },
         Hook::Scan,
         ButtonStyle::Primary,
      )?,
      None,
   );
   actions.insert(
      &make_button("Copy JSON backup", Hook::CopyJson, ButtonStyle::Secondary)?,
      None,
   );
   actions.insert(
      &make_button("Copy TXT backup", Hook::CopyTxt, ButtonStyle::Secondary)?,
      None,
   );
   actions.insert(
      &make_button("Look up server ID", Hook::ServerLookup, ButtonStyle::Ghost)?,
      None,
   );
   root.insert(&actions, None);

   add_text(
      &root,
      "Rejoining a server with its ID\nMissMeNot saves server IDs, not invitation links. To look up a server using only its ID, it is suggested to use:\nhttps://discorder.tools/discord-server-id-lookup/\nA lookup cannot guarantee access to private servers or bypass bans.",
      TextStyle::Body,
      &mut next_tag,
   )?;

   if let Some(backup) = backup {
      add_text(
         &root,
         "Account identifiers",
         TextStyle::Heading,
         &mut next_tag,
      )?;

      let account = &backup.account;
      let account_text = format!(
         "User ID: {}\nUsername: {}\nGlobal name: {}\nEmail: {}\nAccount created: {}\nEmail verified: {}\nMFA enabled: {}\nLast backup: {}",
         nonempty(&account.id),
         nonempty(&account.username),
         account.global_name.as_deref().unwrap_or("not available"),
         account.email.as_deref().unwrap_or("not returned by Discord"),
         account.account_created_at.as_deref().unwrap_or("not available"),
         option_bool(account.verified),
         option_bool(account.mfa_enabled),
         backup.exported_at
      );
      add_text(&root, &account_text, TextStyle::Body, &mut next_tag)?;

      add_text(&root, "Backup contents and freshness", TextStyle::Heading, &mut next_tag)?;
      let summary = format!(
         "Servers: {} — {}\nFriends: {} — {}\nFavorite GIF links: {} — {}",
         backup.servers.len(),
         backup.section_status.servers.status,
         backup.friends.len(),
         backup.section_status.friends.status,
         backup.favorite_gifs.len(),
         backup.section_status.favorite_gifs.status
      );
      add_text(&root, &summary, TextStyle::Body, &mut next_tag)?;

      let details = format!(
         "{}\n\n{}\n\n{}",
         status_description("Servers", &backup.section_status.servers),
         status_description("Friends", &backup.section_status.friends),
         status_description("Favorite GIFs", &backup.section_status.favorite_gifs)
      );
      add_text(&root, &details, TextStyle::Muted, &mut next_tag)?;

      add_text(&root, "Servers", TextStyle::Heading, &mut next_tag)?;
      add_text(&root, &preview_servers(&backup.servers), TextStyle::Body, &mut next_tag)?;

      add_text(&root, "Friends", TextStyle::Heading, &mut next_tag)?;
      add_text(&root, &preview_friends(&backup.friends), TextStyle::Body, &mut next_tag)?;

      add_text(&root, "Favorite GIF links", TextStyle::Heading, &mut next_tag)?;
      add_text(&root, &preview_gifs(&backup.favorite_gifs), TextStyle::Body, &mut next_tag)?;

      let mut warnings = Vec::new();
      if let Some(warning) = &backup.warnings.servers {
         warnings.push(format!("Servers: {}", clean_text(warning)));
      }
      if let Some(warning) = &backup.warnings.friends {
         warnings.push(format!("Friends: {}", clean_text(warning)));
      }
      if let Some(warning) = &backup.warnings.favorite_gifs {
         warnings.push(format!("Favorite GIFs: {}", clean_text(warning)));
      }
      if !warnings.is_empty() {
         add_text(&root, "Scan warnings", TextStyle::Heading, &mut next_tag)?;
         add_text(&root, &warnings.join("\n"), TextStyle::Muted, &mut next_tag)?;
      }
   } else {
      add_text(
         &root,
         "No backup created yet\nSelect 'Scan account & save backup'. When complete, export JSON and TXT and keep them somewhere outside Discord and outside the device running Phoenix.",
         TextStyle::Body,
         &mut next_tag,
      )?;
   }

   add_text(
      &root,
      "Recovery limitations and safety\nMissMeNot is a reference backup, not an account restore tool. It cannot reverse a termination, restore messages, re-add friends or make you a member of servers. Access remains subject to Discord and server rules.\n\nExports contain identifying information, including your account email when Discord returns it. Store them privately. They never include passwords, session tokens or MFA recovery codes.\n\nPhoenix's plugin API copies exports to the clipboard. Paste the contents into a text editor and save as MissMeNot-backup.json or MissMeNot-backup.txt.",
      TextStyle::Muted,
      &mut next_tag,
   )?;

   let mounted = open_page("MissMeNot Account Backup", &root)
      .map_err(|error| error.name().to_owned())?;

   PAGE.set(Some(Page {
      _mounted: mounted,
      _root: root,
   }));

   Ok(())
}

fn create_header_button() -> Result<(), String> {
   let node = Node::create(
      u32::from(Hook::Header),
      &Component::Button(Button {
         label: "MissMeNot".to_owned(),
         icon: Some(Icon::Mana("Collection".to_owned())),
         style: ButtonStyle::Icon,
         active: false,
         disabled: false,
      }),
   )
   .map_err(|error| error.name().to_owned())?;

   let mounted = mount(Slot::HeaderActions.name(), &node)
      .map_err(|error| error.name().to_owned())?;

   HEADER.set(Some(Header {
      _mounted: mounted,
      _node: node,
   }));

   Ok(())
}

struct MissMeNot;

#[sunbird_sdk::plugin(
   tags: Hook,
   grants: [discord_read],
   description: "Backs up your Discord account identifiers, servers, friends and favorite GIF links to JSON or TXT",
   version: "1.1.2",
   author: "Toxin.Zero",
)]
impl Plugin for MissMeNot {
   async fn init() -> Result<(), String> {
      define_plugin_settings();

      let loaded = storage::get(STORAGE_BACKUP)
         .and_then(|text| Backup::parse(&text))
         .map(normalize_backup);

      if let Some(backup) = loaded {
         // Migrate old JS backups to the Rust plugin's current, minimal schema.
         if let Err(error) = backup_saved(&backup) {
            write(Level::Warn, &format!("{PLUGIN_NAME}: migrating saved backup: {error}"));
         }
         STATE.with_borrow_mut(|state| state.backup = Some(backup));
      }

      if let Err(error) = create_header_button() {
         write(
            Level::Info,
            &format!("{PLUGIN_NAME}: header button unavailable on this build: {error}"),
         );
      }

      show_notice("Ready to create an account-recovery backup.");
      Ok(())
   }

   async fn ui_event(tag: Hook, event: Event, _place: sunbird::plugin::types::Place) {
      if tag == Hook::PageRoot && matches!(event, Event::Dismissed) {
         PAGE.set(None);
         return;
      }

      if !matches!(event, Event::Press) {
         return;
      }

      match tag {
         Hook::Header => {
            if let Err(error) = render_main_page() {
               toast(&format!("Could not open MissMeNot: {error}"));
               write(Level::Warn, &format!("{PLUGIN_NAME}: opening page: {error}"));
            }
         },
         Hook::Scan => scan_account().await,
         Hook::CopyJson => copy_json_backup(),
         Hook::CopyTxt => copy_txt_backup(),
         Hook::ServerLookup => lookup_server_by_id(),
         Hook::PageRoot => {},
      }
   }

   async fn setting_pressed(key: String) {
      match key.as_str() {
         "serverIdLookup" => {
            copy(SERVER_LOOKUP_URL);
            toast("Discorder.tools server ID lookup URL copied to the clipboard.");
         },
         _ => {},
      }
   }
}
