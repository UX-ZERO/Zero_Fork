use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
};

use exports::sunbird::plugin::ui_handler;
use sunbird::plugin::{
    discord::{
        self,
        Response as DiscordResponse,
    },
    discord_write::{
        send,
        Write,
        WriteMethod,
    },
    host::{
        current_user,
        sleep,
    },
    json::{
        Kind,
        Value,
    },
    log::{
        write,
        Level,
    },
    types::{
        Icon,
        Place,
    },
    ui::{
        Align,
        Button,
        ButtonStyle,
        Component,
        Dialog,
        DialogSize,
        Mounted,
        Node,
        Space,
        Stack,
        Text,
        TextStyle,
        mount,
        open_dialog as open_ui_dialog,
        toast,
    },
};

use sunbird_sdk::Slot;

const DEFAULT_COUNT: usize = 100;
const MAX_COUNT_F64: f64 = 15000.0;
const PAGE_SIZE: usize = 100;
const SCAN_DELAY_MS: u32 = 250;
const DELETE_DELAY_MS: u32 = 550;
const RATE_LIMIT_RETRY_DELAY_MS: u32 = 7000;
const MAX_RATE_LIMIT_RETRIES: usize = 10;

#[derive(sunbird_sdk::Settings)]
struct Options {
    #[setting(
        key = "messageCount",
        title = "Messages to erase",
        description = "Number of your newest messages to delete. Range: 1–15,000.",
        default = 100.0
    )]
    message_count: f64,
}

#[derive(Clone, Copy, PartialEq, Eq, sunbird_sdk::Tag)]
enum Hook {
    Header,
    Dialog,
    Latest,
    All,
    Cancel,
}

struct Pending {
    channel_id: u64,
    user_id: u64,
    limit: usize,
    mounted: Mounted,
}

thread_local! {
    static HEADER_BUTTON: RefCell<Option<(Node, Mounted)>> =
        const { RefCell::new(None) };

    static PENDING: RefCell<Option<Pending>> =
        const { RefCell::new(None) };

    static BUSY: Cell<bool> =
        const { Cell::new(false) };

    static CANCELLED: Cell<bool> =
        const { Cell::new(false) };
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EraseMode {
    Count,
    All,
}

struct EraseSummary {
    found: usize,
    deleted: usize,
    missing: usize,
    cancelled: bool,
}

struct EraseFailure {
    reason: String,
    deleted: usize,
}

#[derive(Clone, Copy)]
enum RequestMethod {
    Get,
    Delete,
}

fn configured_count() -> usize {
    let value = Options::load().message_count;

    if !value.is_finite() {
        return DEFAULT_COUNT;
    }

    let bounded = value.floor().clamp(1.0, MAX_COUNT_F64);

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "The value is clamped to a positive integer range."
    )]
    {
        bounded as usize
    }
}

fn header_component(running: bool) -> Component {
    Component::Button(Button {
        label: if running {
            "Stop Quick Erase Za Hando".to_owned()
        } else {
            "Quick Erase Za Hando".to_owned()
        },
        icon: Some(Icon::Mana("Trash".to_owned())),
        style: ButtonStyle::Icon,
        active: false,
        disabled: false,
    })
}

fn update_header_button(running: bool) {
    HEADER_BUTTON.with_borrow(|held| {
        if let Some((node, _mounted)) = held {
            let _ = node.update(&header_component(running));
        }
    });
}

fn add_dialog_text(
    root: &Node,
    text: &str,
    style: TextStyle,
) -> Result<(), String> {
    let node = Node::create(
        Hook::Dialog.into(),
        &Component::Text(Text {
            value: text.to_owned(),
            style,
            color: None,
        }),
    )
    .map_err(|error| error.name().to_owned())?;

    root.insert(&node, None);
    Ok(())
}

fn add_dialog_button(
    footer: &Node,
    tag: Hook,
    label: &str,
    style: ButtonStyle,
) -> Result<(), String> {
    let node = Node::create(
        tag.into(),
        &Component::Button(Button {
            label: label.to_owned(),
            icon: None,
            style,
            active: false,
            disabled: false,
        }),
    )
    .map_err(|error| error.name().to_owned())?;

    footer.insert(&node, None);
    Ok(())
}

fn show_dialog(
    channel_id: u64,
    limit: usize,
) -> Result<Mounted, String> {
    let root = Node::create(
        Hook::Dialog.into(),
        &Component::Column(Stack {
            gap: Space::Sm,
            align: Align::Stretch,
            wrap: false,
        }),
    )
    .map_err(|error| error.name().to_owned())?;

    add_dialog_text(
        &root,
        "Only messages sent by your signed-in account will be deleted.",
        TextStyle::Body,
    )?;

    add_dialog_text(
        &root,
        &format!("Configured amount: {limit} messages."),
        TextStyle::Muted,
    )?;

    add_dialog_text(
        &root,
        "Deletion starts immediately after you select an action.",
        TextStyle::Muted,
    )?;

    let footer = Node::create(
        Hook::Dialog.into(),
        &Component::Row(Stack {
            gap: Space::Sm,
            align: Align::Center,
            wrap: false,
        }),
    )
    .map_err(|error| error.name().to_owned())?;

    add_dialog_button(
        &footer,
        Hook::Latest,
        &format!("Delete latest {limit} messages"),
        ButtonStyle::Danger,
    )?;

    add_dialog_button(
        &footer,
        Hook::All,
        "Delete ALL my messages",
        ButtonStyle::Danger,
    )?;

    add_dialog_button(
        &footer,
        Hook::Cancel,
        "Cancel",
        ButtonStyle::Secondary,
    )?;

    open_ui_dialog(
        &Dialog {
            title: "Quick Erase Za Hando".to_owned(),
            subtitle: Some(format!("Chat ID: {channel_id}")),
            size: DialogSize::Medium,
        },
        &root,
        Some(&footer),
    )
    .map_err(|error| error.name().to_owned())
}

fn handle_header_press(place: Place) {
    if BUSY.get() {
        CANCELLED.set(true);
        toast("Quick Erase Za Hando will stop after the current request.");
        return;
    }

    let previous = PENDING.with_borrow_mut(|pending| pending.take());
    drop(previous);

    let Some(channel_id) = place.channel else {
        toast("Open a server channel or DM first.");
        return;
    };

    let Some(user_id) = current_user() else {
        toast("Could not identify your signed-in Discord account.");
        return;
    };

    let limit = configured_count();

    match show_dialog(channel_id, limit) {
        Ok(mounted) => {
            PENDING.with_borrow_mut(|pending| {
                *pending = Some(Pending {
                    channel_id,
                    user_id,
                    limit,
                    mounted,
                });
            });
        }
        Err(reason) => {
            write(
                Level::Warn,
                &format!("quick-erase: opening dialog: {reason}"),
            );
            toast(&format!("Could not open Quick Erase: {reason}"));
        }
    }
}

async fn request_with_retry(
    method: RequestMethod,
    path: &str,
) -> Result<DiscordResponse, String> {
    let mut retries = 0usize;

    loop {
        if CANCELLED.get() {
            return Err("Operation cancelled.".to_owned());
        }

        let response = match method {
            RequestMethod::Get => discord::get(path.to_owned())
                .await
                .map_err(|error| format!("{error:?}"))?,
            RequestMethod::Delete => send(Write {
                method: WriteMethod::Delete,
                path: path.to_owned(),
                body: None,
            })
            .await
            .map_err(|error| format!("{error:?}"))?,
        };

        if response.status != 429 {
            return Ok(response);
        }

        if retries >= MAX_RATE_LIMIT_RETRIES {
            return Err(format!(
                "Discord repeatedly rate-limited the request after {MAX_RATE_LIMIT_RETRIES} retries."
            ));
        }

        retries += 1;

        toast(&format!(
            "Discord rate limit reached. Retry {retries}/{MAX_RATE_LIMIT_RETRIES} in 7 seconds..."
        ));

        sleep(RATE_LIMIT_RETRY_DELAY_MS).await;

        if CANCELLED.get() {
            return Err("Operation cancelled.".to_owned());
        }
    }
}

fn response_error(
    response: &DiscordResponse,
    operation: &str,
) -> String {
    let mut detail = format!("HTTP {}", response.status);

    if let Some(message) = Value::parse(&response.body)
        .and_then(|value| value.get("message"))
        .and_then(|value| value.text())
    {
        detail.push_str(": ");
        detail.push_str(&message);
    }

    format!("{operation}: {detail}")
}

fn message_id(message: &Value) -> Option<u64> {
    message.get("id").and_then(|value| value.unsigned())
}

fn message_author_id(message: &Value) -> Option<u64> {
    message
        .get("author")
        .and_then(|author| author.get("id"))
        .and_then(|value| value.unsigned())
}

async fn fetch_message_page(
    channel_id: u64,
    before: Option<u64>,
) -> Result<Vec<Value>, String> {
    let mut path = format!(
        "/channels/{channel_id}/messages?limit={PAGE_SIZE}"
    );

    if let Some(before) = before {
        path.push_str(&format!("&before={before}"));
    }

    let response = request_with_retry(RequestMethod::Get, &path).await?;

    if !(200..300).contains(&response.status) {
        return Err(response_error(
            &response,
            "Could not read chat history",
        ));
    }

    let messages = Value::parse(&response.body)
        .ok_or_else(|| "Discord returned invalid message JSON.".to_owned())?;

    if messages.kind() != Kind::Array {
        return Err(
            "Discord returned an unexpected message response.".to_owned()
        );
    }

    Ok(messages.items())
}

async fn collect_own_messages(
    channel_id: u64,
    user_id: u64,
    mode: EraseMode,
    limit: usize,
) -> Result<Vec<u64>, String> {
    let mut message_ids = Vec::new();
    let mut seen = HashSet::new();
    let mut before: Option<u64> = None;
    let mut pages = 0usize;
    let mut scanned = 0usize;

    loop {
        if CANCELLED.get() {
            break;
        }

        let messages = fetch_message_page(channel_id, before).await?;

        if messages.is_empty() {
            break;
        }

        pages += 1;
        scanned += messages.len();

        let next_cursor = messages.last().and_then(message_id);

        if next_cursor.is_none() || next_cursor == before {
            break;
        }

        for message in &messages {
            if CANCELLED.get() {
                break;
            }

            if message_author_id(message) != Some(user_id) {
                continue;
            }

            let Some(id) = message_id(message) else {
                continue;
            };

            if seen.insert(id) {
                message_ids.push(id);
            }

            if mode == EraseMode::Count && message_ids.len() >= limit {
                break;
            }
        }

        if mode == EraseMode::Count && message_ids.len() >= limit {
            break;
        }

        if CANCELLED.get() || messages.len() < PAGE_SIZE {
            break;
        }

        before = next_cursor;

        if pages % 10 == 0 {
            toast(&format!(
                "Scanning chat history: {scanned} messages checked..."
            ));
        }

        sleep(SCAN_DELAY_MS).await;
    }

    Ok(message_ids)
}

async fn erase_messages(
    channel_id: u64,
    user_id: u64,
    mode: EraseMode,
    limit: usize,
) -> Result<EraseSummary, EraseFailure> {
    let message_ids = collect_own_messages(
        channel_id,
        user_id,
        mode,
        limit,
    )
    .await
    .map_err(|reason| EraseFailure {
        reason,
        deleted: 0,
    })?;

    if CANCELLED.get() {
        return Ok(EraseSummary {
            found: message_ids.len(),
            deleted: 0,
            missing: 0,
            cancelled: true,
        });
    }

    if message_ids.is_empty() {
        toast("No messages authored by you were found in this chat.");

        return Ok(EraseSummary {
            found: 0,
            deleted: 0,
            missing: 0,
            cancelled: false,
        });
    }

    toast(&format!(
        "Found {} of your messages. Starting deletion...",
        message_ids.len()
    ));

    let mut deleted = 0usize;
    let mut missing = 0usize;

    for (index, message_id) in message_ids.iter().enumerate() {
        if CANCELLED.get() {
            break;
        }

        let path = format!(
            "/channels/{channel_id}/messages/{message_id}"
        );

        let response = request_with_retry(
            RequestMethod::Delete,
            &path,
        )
        .await
        .map_err(|reason| EraseFailure {
            reason,
            deleted,
        })?;

        match response.status {
            404 => {
                missing += 1;
            }
            403 => {
                return Err(EraseFailure {
                    reason: format!(
                        "Discord refused permission to delete message {message_id} (HTTP 403)."
                    ),
                    deleted,
                });
            }
            401 => {
                return Err(EraseFailure {
                    reason: "Discord rejected the request. Check your logged-in session (HTTP 401).".to_owned(),
                    deleted,
                });
            }
            status if (200..300).contains(&status) => {
                deleted += 1;
            }
            _ => {
                return Err(EraseFailure {
                    reason: response_error(
                        &response,
                        "Message deletion failed",
                    ),
                    deleted,
                });
            }
        }

        let processed = index + 1;

        if processed % 25 == 0 || processed == message_ids.len() {
            toast(&format!(
                "Quick Erase: {deleted} deleted, {processed}/{} processed.",
                message_ids.len()
            ));
        }

        if processed < message_ids.len() && !CANCELLED.get() {
            sleep(DELETE_DELAY_MS).await;
        }
    }

    Ok(EraseSummary {
        found: message_ids.len(),
        deleted,
        missing,
        cancelled: CANCELLED.get(),
    })
}

async fn start_selected(mode: EraseMode) {
    if BUSY.get() {
        return;
    }

    let pending = PENDING.with_borrow_mut(|slot| slot.take());

    let Some(pending) = pending else {
        return;
    };

    if BUSY.replace(true) {
        return;
    }

    let Pending {
        channel_id,
        user_id,
        limit,
        mounted,
    } = pending;

    drop(mounted);

    CANCELLED.set(false);
    update_header_button(true);
    toast("Quick Erase Za Hando: scanning your messages...");

    let result = erase_messages(
        channel_id,
        user_id,
        mode,
        limit,
    )
    .await;

    match result {
        Ok(summary) => {
            if summary.cancelled {
                if summary.deleted == 0 {
                    toast("Quick Erase stopped. No messages were deleted.");
                } else {
                    toast(&format!(
                        "Quick Erase stopped. {} messages deleted.",
                        summary.deleted
                    ));
                }
            } else if summary.found > 0 {
                toast(&format!(
                    "Quick Erase completed. {} messages deleted.",
                    summary.deleted
                ));
            }

            if summary.missing > 0 {
                toast(&format!(
                    "{} messages were already unavailable.",
                    summary.missing
                ));
            }
        }
        Err(failure) => {
            let message = if CANCELLED.get() {
                if failure.deleted > 0 {
                    format!(
                        "Quick Erase stopped after deleting {} messages.",
                        failure.deleted
                    )
                } else {
                    "Quick Erase stopped. No messages were deleted.".to_owned()
                }
            } else if failure.deleted > 0 {
                format!(
                    "Quick Erase stopped after deleting {} messages. Error: {}",
                    failure.deleted,
                    failure.reason
                )
            } else {
                format!("Quick Erase failed: {}", failure.reason)
            };

            toast(&message);

            write(
                Level::Warn,
                &format!("quick-erase: {}", failure.reason),
            );
        }
    }

    BUSY.set(false);
    CANCELLED.set(false);
    update_header_button(false);
}

struct QuickErase;

#[sunbird_sdk::plugin(
    tags: Hook,
    settings: Options,
    grants: [discord_write],
    description: "Deletes your own messages in the current server channel or DM.",
    version: "1.0.4",
    author: "Toxin.Zero",
)]
impl Plugin for QuickErase {
    async fn init() -> Result<(), String> {
        let node = Node::create(
            Hook::Header.into(),
            &header_component(false),
        )
        .map_err(|error| error.name().to_owned())?;

        match mount(Slot::HeaderActions.name(), &node) {
            Ok(mounted) => {
                HEADER_BUTTON.with_borrow_mut(|held| {
                    *held = Some((node, mounted));
                });
            }
            Err(error) => {
                write(
                    Level::Warn,
                    &format!(
                        "quick-erase: could not mount header button: {}",
                        error.name()
                    ),
                );
            }
        }

        Ok(())
    }

    async fn ui_event(
        tag: Hook,
        event: ui_handler::Event,
        place: Place,
    ) {
        match event {
            ui_handler::Event::Dismissed => {}
            ui_handler::Event::Press => {
                match tag {
                    Hook::Header => {
                        handle_header_press(place);
                    }
                    Hook::Latest => {
                        start_selected(EraseMode::Count).await;
                    }
                    Hook::All => {
                        start_selected(EraseMode::All).await;
                    }
                    Hook::Cancel => {
                        let pending = PENDING.with_borrow_mut(|slot| slot.take());
                        drop(pending);
                    }
                    Hook::Dialog => {}
                }
            }
            _ => {}
        }
    }
}
