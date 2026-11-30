const TAG = "read-all-notifications";
const LABEL = "Read all notifications";

const DESKTOP = ["windows", "linux", "macos"].includes(phoenix.platform);

type Json = Record<string, unknown>;

const settings = phoenix.settings.define({
  clearGuilds: {
    type: "switch",
    title: "Clear unread servers",
    description: "Mark unread servers as read when the header button is pressed",
    default: true,
  },

  includeMuted: {
    type: "switch",
    title: "Include muted servers",
    description: "When disabled, only servers with a confirmed unmuted state are marked read",
    default: true,
  },

  blacklistedGuildIds: {
    type: "text",
    title: "Blacklisted server IDs",
    description: "Comma-separated server IDs to skip",
    default: "",
  },
});

let disposed = false;
let busy = false;
let generation = 0;
let removeHeaderButton: (() => void) | null = null;

const isObj = (value: unknown): value is Json =>
  typeof value === "object" && value !== null && !Array.isArray(value);

const str = (value: unknown): string => (typeof value === "string" ? value : "");

function isCurrent(runId: number): boolean {
  return !disposed && generation === runId;
}

function ensureCurrent(runId: number): void {
  if (!isCurrent(runId)) {
    throw new Error("Plugin was unloaded during the operation");
  }
}

function toast(message: string): void {
  if (!disposed) {
    phoenix.ui.toast(message);
  }
}

function parseJson(value: unknown): unknown {
  if (typeof value !== "string" || value.length === 0) {
    return null;
  }

  try {
    return JSON.parse(value) as unknown;
  } catch {
    return null;
  }
}

function unpadSnowflake(value: unknown): string {
  return String(value ?? "").replace(/^0+/, "");
}

function getBlacklist(): Set<string> {
  const result = new Set<string>();

  for (const part of str(settings.blacklistedGuildIds).split(",")) {
    const id = part.trim();

    if (id) {
      result.add(id);
    }
  }

  return result;
}

// Read the current signed-in account.
async function getAccountId(runId: number): Promise<string> {
  ensureCurrent(runId);

  const user: unknown = await phoenix.discord.me();

  ensureCurrent(runId);

  if (!isObj(user) || typeof user.id !== "string" || !user.id) {
    throw new Error("The signed-in account is not available yet");
  }

  return user.id;
}

// Prevent a queued operation from continuing under another account.
async function verifyAccount(runId: number, expectedId: string): Promise<void> {
  ensureCurrent(runId);

  const user: unknown = await phoenix.discord.me();

  ensureCurrent(runId);

  if (!isObj(user) || user.id !== expectedId) {
    throw new Error(
      "The active Discord account changed; no further acknowledgements were sent"
    );
  }
}

interface DiscoveredUnread {
  guildIds: string[];
  directMessages: number;
}

// Retrieve unread channels using Phoenix's native command.
async function discoverUnreadGuilds(runId: number, accountId: string): Promise<DiscoveredUnread> {
  ensureCurrent(runId);

  const result: unknown = await phoenix.discord.command("list_unread_channels");

  ensureCurrent(runId);

  await verifyAccount(runId, accountId);

  if (!Array.isArray(result)) {
    throw new Error("list_unread_channels returned an unexpected result");
  }

  const guildIds = new Set<string>();
  let directMessages = 0;

  for (const entry of result) {
    if (!isObj(entry)) continue;

    if (typeof entry.guild_id === "string" && entry.guild_id.length > 0) {
      guildIds.add(entry.guild_id);
    } else {
      directMessages++;
    }
  }

  return {
    guildIds: [...guildIds],
    directMessages,
  };
}

interface MuteReadResult {
  allowed: string[];
  muted: number;
  unknown: number;
}

// Retrieve mute settings from Phoenix's local cache.
// Never interpret a failed query as an unmuted server.
async function readMuteStates(
  guildIds: string[],
  runId: number,
  accountId: string
): Promise<MuteReadResult> {
  ensureCurrent(runId);

  const rows: unknown = await phoenix.stores.sql(
    "SELECT k, CAST(v AS TEXT) AS v FROM user_guild_settings"
  );

  ensureCurrent(runId);

  await verifyAccount(runId, accountId);

  if (!Array.isArray(rows)) {
    throw new Error("The mute-settings query did not return rows");
  }

  const states = new Map<string, boolean>();

  for (const row of rows) {
    if (!isObj(row)) continue;

    const value = parseJson(row.v);

    if (!isObj(value)) continue;

    const keyParts = str(row.k).split(":");

    const keyGuildId = unpadSnowflake(keyParts[keyParts.length - 1]);

    const guildId =
      typeof value.guild_id === "string" && value.guild_id
        ? value.guild_id
        : keyGuildId;

    if (!guildId || typeof value.muted !== "boolean") {
      continue;
    }

    states.set(guildId, value.muted);
  }

  const allowed: string[] = [];

  let muted = 0;
  let unknown = 0;

  for (const guildId of guildIds) {
    if (!states.has(guildId)) {
      unknown++;
    } else if (states.get(guildId) === true) {
      muted++;
    } else {
      allowed.push(guildId);
    }
  }

  return {
    allowed,
    muted,
    unknown,
  };
}

async function runReadAll(): Promise<void> {
  if (disposed || busy) return;

  if (!DESKTOP) {
    toast("Read all servers is supported on Desktop Phoenix only");
    return;
  }

  if (!settings.clearGuilds) {
    toast("Server acknowledgement is disabled in plugin settings");
    return;
  }

  busy = true;

  const runId = ++generation;

  try {
    toast("Checking unread servers...");

    // Identify the account before discovering unread channels.
    const accountId = await getAccountId(runId);

    const discovered = await discoverUnreadGuilds(runId, accountId);

    const blacklist = getBlacklist();

    const notBlacklisted = discovered.guildIds.filter((id) => !blacklist.has(id));

    const blacklistedCount = discovered.guildIds.length - notBlacklisted.length;

    if (notBlacklisted.length === 0) {
      if (discovered.guildIds.length === 0 && discovered.directMessages === 0) {
        toast("No unread notifications found");
      } else if (discovered.directMessages > 0 && discovered.guildIds.length === 0) {
        toast(
          "Only unread DMs found; DM acknowledgement is not supported by the native plugin API"
        );
      } else {
        toast(`No eligible servers (${blacklistedCount} blacklisted)`);
      }

      return;
    }

    let eligibleGuildIds = notBlacklisted;

    let mutedCount = 0;
    let unknownMuteCount = 0;

    // If muted servers are excluded, every selected server must have
    // a confirmed mute state before it can be acknowledged.
    if (!settings.includeMuted) {
      const muteResult = await readMuteStates(notBlacklisted, runId, accountId);

      eligibleGuildIds = muteResult.allowed;
      mutedCount = muteResult.muted;
      unknownMuteCount = muteResult.unknown;

      if (unknownMuteCount > 0) {
        phoenix.log.warn(
          `${TAG}: skipped ${unknownMuteCount} server(s) because their mute state could not be confirmed`
        );
      }
    }

    if (eligibleGuildIds.length === 0) {
      const reasons: string[] = [];

      if (blacklistedCount) {
        reasons.push(`${blacklistedCount} blacklisted`);
      }

      if (mutedCount) {
        reasons.push(`${mutedCount} muted`);
      }

      if (unknownMuteCount) {
        reasons.push(`${unknownMuteCount} with unknown mute state`);
      }

      toast(`No servers marked as read (${reasons.join(", ") || "none eligible"})`);

      return;
    }

    // Check plugin lifetime and account immediately before writing.
    await verifyAccount(runId, accountId);

    ensureCurrent(runId);

    // Native Phoenix command; the host API accepts guild_ids only.
    await phoenix.discord.command("ack_guilds", {
      guild_ids: eligibleGuildIds,
    });

    ensureCurrent(runId);

    let postWriteAccountChanged = false;
    try {
      await verifyAccount(runId, accountId);
    } catch {
      postWriteAccountChanged = true;
    }

    const details: string[] = [`${eligibleGuildIds.length} server(s) submitted`];

    if (discovered.directMessages > 0) {
      details.push(`${discovered.directMessages} DM channel(s) left unchanged`);
    }

    if (blacklistedCount > 0) {
      details.push(`${blacklistedCount} blacklisted skipped`);
    }

    if (mutedCount > 0) {
      details.push(`${mutedCount} muted skipped`);
    }

    if (unknownMuteCount > 0) {
      details.push(`${unknownMuteCount} unknown mute state skipped`);
    }

    if (postWriteAccountChanged) {
      phoenix.log.warn(
        `${TAG}: active account changed after submitting read acknowledgement (${details.join("; ")})`
      );
      toast(
        `Read acknowledgement sent (${details.join("; ")}), but the active account changed afterward`
      );
      return;
    }

    phoenix.log.info(`${TAG}: ${details.join("; ")}`);

    toast(`Read acknowledgement sent: ${details.join("; ")}`);
  } catch (error: unknown) {
    if (!isCurrent(runId)) return;

    phoenix.log.warn(`${TAG}: ${String(error)}`);

    toast("Could not mark servers as read. Check the Sunbird plugin console.");
  } finally {
    if (generation === runId) {
      busy = false;
    }
  }
}

// Keep the original button location: channel header.
if (DESKTOP) {
  try {
    removeHeaderButton = phoenix.ui.addHeaderButton({
      icon: "res://ic_mana_checkmark_large",
      label: LABEL,

      onPress() {
        void runReadAll();
      },
    });
  } catch (error: unknown) {
    phoenix.log.warn(
      `${TAG}: could not register the channel-header button: ${String(error)}`
    );
  }
} else {
  phoenix.log.info(`${TAG}: native server acknowledgement is Desktop-only`);
}

// Invalidate active work and remove the button when unloaded.
phoenix.onUnload(() => {
  disposed = true;

  generation++;
  busy = false;

  if (typeof removeHeaderButton === "function") {
    try {
      removeHeaderButton();
    } catch (error: unknown) {
      phoenix.log.warn(`${TAG}: button cleanup failed: ${String(error)}`);
    }
  }
});
