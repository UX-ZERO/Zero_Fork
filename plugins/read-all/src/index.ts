// Like Vencord's ReadAllNotificationsButton: a button under Home in the server
// list that marks every unread server as read at once.
//
// It goes through the client's own commands, the ones its "Mark As Read" on a
// server runs, so the plugin sends no request of its own.

interface UnreadChannel {
  guild_id?: string | null;
}

interface MuteSettings {
  state?: { muted?: boolean; expired?: boolean };
}

const settings = phoenix.settings.define({
  includeMuted: {
    type: "switch",
    title: "Include muted servers",
    description: "When off, muted servers are skipped",
    default: true,
  },
  blacklistedGuildIds: {
    type: "text",
    title: "Blacklisted server IDs",
    description: "Comma-separated server IDs to skip",
    default: "",
  },
});

let busy = false;

const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;

async function isMuted(guildId: string): Promise<boolean> {
  const { state } = await phoenix.discord.command<MuteSettings>("guild_mute_settings", {
    guild_id: guildId,
  });
  return state?.muted === true && state.expired !== true;
}

async function readAll(): Promise<void> {
  if (busy) return;
  busy = true;
  try {
    const unread = await phoenix.discord.command<UnreadChannel[]>("list_unread_channels");
    if (!Array.isArray(unread)) throw new Error("unexpected list_unread_channels response");

    const servers = new Set<string>();
    let dms = 0;
    for (const entry of unread) {
      if (typeof entry?.guild_id === "string" && entry.guild_id) servers.add(entry.guild_id);
      else dms++;
    }

    const blacklist = new Set(
      settings.blacklistedGuildIds
        .split(",")
        .map((id) => id.trim())
        .filter(Boolean),
    );
    const candidates = [...servers].filter((id) => !blacklist.has(id));
    const blacklisted = servers.size - candidates.length;

    let eligible = candidates;
    let muted = 0;
    if (!settings.includeMuted && candidates.length > 0) {
      const states = await Promise.all(candidates.map(isMuted));
      eligible = candidates.filter((_, i) => !states[i]);
      muted = candidates.length - eligible.length;
    }

    const skipped = [
      blacklisted > 0 && `${blacklisted} blacklisted`,
      muted > 0 && `${muted} muted`,
    ].filter((s): s is string => typeof s === "string");

    if (eligible.length === 0) {
      if (skipped.length > 0) {
        phoenix.ui.toast(`No servers marked as read (${skipped.join(", ")})`);
      } else if (dms > 0) {
        phoenix.ui.toast(`No unread servers (${plural(dms, "unread DM")} left untouched)`);
      } else {
        phoenix.ui.toast("No unread servers");
      }
      return;
    }

    await phoenix.discord.command("ack_guilds", { guild_ids: eligible });
    const suffix = skipped.length > 0 ? ` (${skipped.join(", ")} skipped)` : "";
    phoenix.ui.toast(`Marked ${plural(eligible.length, "server")} as read${suffix}`);
  } finally {
    busy = false;
  }
}

const button = phoenix.ui.addServerListButton?.({
  label: "Read All",
  onPress() {
    readAll().catch((err) => {
      phoenix.log.warn(`read-all: ${err}`);
      phoenix.ui.toast("Couldn't mark servers as read");
    });
  },
});

if (!button) phoenix.log.info("read-all: this Sunbird can't add buttons to the server list");
