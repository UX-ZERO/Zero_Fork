// @description Declutters Discord by hiding selected interface elements and toggling the channel sidebar from the chat header.
// @version 0.1.5
// @author Toxin.Zero

"use strict";

(() => {
  type ToggleValue = "on" | "off";
  type Remover = () => void;
  type HeaderButtonHandle = Remover & {
    update?: (opts: { label?: string; icon?: string }) => void;
  };

  interface ActiveAction {
    label: string;
    remove: Remover;
  }

  interface DesiredAction {
    label: string;
    apply: () => Remover | null | undefined;
  }

  const active = new Map<string, ActiveAction>();
  const reported = new Set<string>();

  let unloading = false;
  let sidebarButton: HeaderButtonHandle | null = null;

  const SIDEBAR_ICON = "res://ic_mana_panel_open";

  function log(level: "debug" | "info" | "warn" | "error", message: string) {
    const logger = phoenix.log && phoenix.log[level];

    if (typeof logger === "function") {
      logger.call(phoenix.log, `[Declutter UI] ${message}`);
    }
  }

  function reportOnce(
    key: string,
    message: string,
    level: "debug" | "info" | "warn" | "error" = "warn"
  ) {
    if (reported.has(key)) return;

    reported.add(key);
    log(level, message);
  }

  // Phoenix select settings are writable. Assigning a value persists the new
  // selection; it does not call onChange, so toggleSidebar() calls reconcile().
  const settings = phoenix.settings.define({
    hideGiftButton: {
      type: "select",
      title: "Hide Nitro Gift button",
      description: "Remove the Gift button from the message composer.",
      options: [
        { value: "on", label: "On" },
        { value: "off", label: "Off" },
      ],
      default: "on" as ToggleValue,
      onChange: reconcile,
    },

    hideDmCallButtons: {
      type: "select",
      title: "Hide direct message call buttons",
      description: "Hide both the voice-call and video-call buttons in direct messages.",
      options: [
        { value: "on", label: "On" },
        { value: "off", label: "Off" },
      ],
      default: "off" as ToggleValue,
      onChange: reconcile,
    },

    hideFriendRequestCount: {
      type: "select",
      title: "Hide friend request counts",
      description:
        "Hide pending-friend-request counts without removing the requests. Desktop Phoenix only.",
      options: [
        { value: "on", label: "On" },
        { value: "off", label: "Off" },
      ],
      default: "off" as ToggleValue,
      onChange: reconcile,
    },

    hideMessageRequestCount: {
      type: "select",
      title: "Hide message request counts",
      description:
        "Hide message-request counts without removing the requests themselves. Desktop Phoenix only.",
      options: [
        { value: "on", label: "On" },
        { value: "off", label: "Off" },
      ],
      default: "off" as ToggleValue,
      onChange: reconcile,
    },

    collapseChannelSidebar: {
      type: "select",
      title: "Collapse channel sidebar",
      description:
        "Controls the channel sidebar. The chat-header button says Hide Sidebar while the sidebar is visible and Show Sidebar while it is collapsed.",
      options: [
        { value: "on", label: "On" },
        { value: "off", label: "Off" },
      ],
      default: "off" as ToggleValue,
      onChange: reconcile,
    },
  });

  function isEnabled(key: keyof typeof settings): boolean {
    return settings[key] === "on";
  }

  function restore(key: string) {
    const entry = active.get(key);
    if (!entry) return;

    active.delete(key);

    try {
      entry.remove();
      reported.delete(`apply:${key}`);
      reported.delete(`no-remover:${key}`);
      reported.delete(`restore:${key}`);
    } catch (error) {
      reportOnce(
        `restore:${key}`,
        `Could not restore ${entry.label}: ${error}`
      );
    }
  }

  function addAction(
    desired: Map<string, DesiredAction>,
    key: string,
    label: string,
    apply: () => Remover | null | undefined
  ) {
    desired.set(key, { label, apply });
  }

  function addHide(
    desired: Map<string, DesiredAction>,
    key: string,
    label: string,
    accessibilityId: string
  ) {
    addAction(desired, key, label, () => {
      if (!phoenix.ui || typeof phoenix.ui.hide !== "function") {
        throw new Error("phoenix.ui.hide() is unavailable in this Phoenix build");
      }

      return phoenix.ui.hide(accessibilityId);
    });
  }

  function sidebarButtonLabel(): string {
    return isEnabled("collapseChannelSidebar") ? "Show Sidebar" : "Hide Sidebar";
  }

  function updateSidebarButton() {
    if (!sidebarButton || typeof sidebarButton.update !== "function") return;

    try {
      sidebarButton.update({ label: sidebarButtonLabel() });
      reported.delete("header-button-update-failed");
    } catch (error) {
      reportOnce(
        "header-button-update-failed",
        `Could not update the sidebar button label: ${error}`
      );
    }
  }

  function toggleSidebar() {
    if (unloading) return;

    try {
      settings.collapseChannelSidebar = isEnabled("collapseChannelSidebar")
        ? "off"
        : "on";

      reconcile();

      if (phoenix.ui && typeof phoenix.ui.toast === "function") {
        phoenix.ui.toast(
          isEnabled("collapseChannelSidebar")
            ? "Channel sidebar hidden"
            : "Channel sidebar shown"
        );
      }
    } catch (error) {
      log("error", `Could not toggle the channel sidebar: ${error}`);
    }
  }

  function ensureSidebarButton() {
    if (sidebarButton) {
      updateSidebarButton();
      return;
    }

    if (!phoenix.ui || typeof phoenix.ui.addHeaderButton !== "function") {
      reportOnce(
        "header-button-unsupported",
        "The sidebar toggle button is unavailable in this Phoenix build. Desktop Phoenix with header-button support is required.",
        "info"
      );
      return;
    }

    try {
      const handle = phoenix.ui.addHeaderButton({
        icon: SIDEBAR_ICON,
        label: sidebarButtonLabel(),
        priority: 0,
        onPress: toggleSidebar,
      }) as HeaderButtonHandle | undefined;

      if (typeof handle !== "function") {
        reportOnce(
          "header-button-failed",
          "Phoenix did not return a valid remover for the sidebar header button."
        );
        return;
      }

      sidebarButton = handle;
      reported.delete("header-button-unsupported");
      reported.delete("header-button-failed");
      updateSidebarButton();
    } catch (error) {
      reportOnce(
        "header-button-failed",
        `Could not create the sidebar toggle button in the chat header: ${error}`
      );
    }
  }

  function desiredActions(): Map<string, DesiredAction> {
    const desired = new Map<string, DesiredAction>();

    if (isEnabled("hideGiftButton")) {
      addHide(
        desired,
        "composer-gift",
        "Nitro Gift button",
        "composer.gift"
      );
    }

    // Phoenix's current Desktop implementation of "dm.call" hides both
    // direct-message call buttons (voice and video) together.
    if (isEnabled("hideDmCallButtons")) {
      addHide(
        desired,
        "dm-call-buttons",
        "Direct message voice and video call buttons",
        "dm.call"
      );
    }

    if (isEnabled("hideFriendRequestCount")) {
      addAction(
        desired,
        "friend-request-count",
        "Friend request counts",
        () => {
          if (!phoenix.ui || typeof phoenix.ui.hideCount !== "function") {
            throw new Error(
              "phoenix.ui.hideCount() is unavailable in this Phoenix build"
            );
          }

          return phoenix.ui.hideCount("friendRequests");
        }
      );
    }

    if (isEnabled("hideMessageRequestCount")) {
      addAction(
        desired,
        "message-request-count",
        "Message request counts",
        () => {
          if (!phoenix.ui || typeof phoenix.ui.hideCount !== "function") {
            throw new Error(
              "phoenix.ui.hideCount() is unavailable in this Phoenix build"
            );
          }

          return phoenix.ui.hideCount("messageRequests");
        }
      );
    }

    if (isEnabled("collapseChannelSidebar")) {
      addAction(
        desired,
        "collapse-channel-sidebar",
        "Channel sidebar",
        () => {
          if (!phoenix.ui || typeof phoenix.ui.collapseChannels !== "function") {
            throw new Error(
              "phoenix.ui.collapseChannels() is unavailable in this Phoenix build"
            );
          }

          return phoenix.ui.collapseChannels();
        }
      );
    }

    return desired;
  }

  function reconcile() {
    if (unloading) return;

    const desired = desiredActions();

    for (const key of [...active.keys()]) {
      if (!desired.has(key)) {
        restore(key);
      }
    }

    for (const [key, target] of desired) {
      if (active.has(key)) continue;

      try {
        const remove = target.apply();

        if (typeof remove === "function") {
          active.set(key, {
            label: target.label,
            remove,
          });
          reported.delete(`apply:${key}`);
          reported.delete(`no-remover:${key}`);
        } else {
          reportOnce(
            `no-remover:${key}`,
            `${target.label} could not be changed by this Phoenix build.`,
            "info"
          );
        }
      } catch (error) {
        reportOnce(
          `apply:${key}`,
          `Could not apply ${target.label}: ${error}`
        );
      }
    }

    ensureSidebarButton();
  }

  reconcile();

  phoenix.onUnload(() => {
    unloading = true;

    if (sidebarButton) {
      try {
        sidebarButton();
      } catch (error) {
        log("debug", `Could not remove the sidebar header button: ${error}`);
      }
      sidebarButton = null;
    }

    for (const key of [...active.keys()]) {
      restore(key);
    }

    active.clear();
    reported.clear();
  });
})();
