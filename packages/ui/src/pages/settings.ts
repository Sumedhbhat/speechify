import type { Settings } from "../shared/api";
import { select, shortcut, toggle, type Binding } from "../shared/controls";
import type { Api, PageDependencies, Page } from "../shared/deps";
import { errorText, createElement, pageHeader, section } from "../shared/ui";

type Hotkey = keyof Settings["hotkeys"];

const HOTKEYS: [Hotkey, string, string][] = [
  [
    "push_to_talk",
    "Push to talk",
    "Hold to dictate, let go to type. Double-tap to keep dictating hands-free.",
  ],
  [
    "hands_free",
    "Hands-free",
    "Press once to start, again to stop. Clear it to use only double-tap.",
  ],
  ["command", "Command", "Speak an instruction for the selected text."],
  ["paste_last", "Paste last", "Type the last dictation again."],
  ["copy_last", "Copy last", "Copy the last dictation."],
  ["cancel", "Cancel", "Stop listening and throw it away."],
];

const LANGUAGES: [string, string][] = [
  ["auto", "Detect automatically"],
  ["en", "English"],
  ["hi", "Hindi"],
  ["bn", "Bengali"],
  ["ta", "Tamil"],
  ["te", "Telugu"],
  ["mr", "Marathi"],
  ["gu", "Gujarati"],
  ["kn", "Kannada"],
  ["ml", "Malayalam"],
  ["es", "Spanish"],
  ["fr", "French"],
  ["de", "German"],
  ["pt", "Portuguese"],
  ["ja", "Japanese"],
  ["zh", "Chinese"],
];

export function createSettingsPage({ api, settings: store }: PageDependencies): Page {
  const body = createElement("div");
  const diagnosticStatus = createElement("p", { className: "hint", "aria-live": "polite" });
  const download = createElement("button", {
    type: "button",
    className: "btn",
    textContent: "Download diagnostics",
    onclick: async () => {
      download.disabled = true;
      diagnosticStatus.textContent = "Saving diagnostics…";
      try {
        const path = await api.exportDiagnostics();
        diagnosticStatus.replaceChildren("Saved to ", createElement("code", { textContent: path }));
      } catch (error) {
        diagnosticStatus.textContent = String(error);
      } finally {
        download.disabled = false;
      }
    },
  });
  const element = createElement("div", { className: "page settings" }, [
    pageHeader("Settings", "Changes are saved as you make them."),
    body,
  ]);

  return {
    element,
    async show() {
      const [settings, status] = await Promise.all([store.load(), api.getStatus()]);
      const on = (binding: Binding<boolean>) => toggle(store, settings, binding);
      body.replaceChildren(
        section(
          "Shortcuts",
          status.shortcuts
            ? "Click Record and press the keys, or tap them twice quickly for a double-tap. A modifier pressed alone keeps its side, so Right Shift leaves the left one for typing; in a combination either side works."
            : status.wayland
              ? "Global shortcuts are not available on Wayland. Bind “speechify --toggle” to a system shortcut instead."
              : status.platform === "macos"
                ? "Speechify cannot see your keyboard yet. Enable the current app under System Settings › Privacy & Security › Accessibility. Access is checked every second. If the switch is already on after an update, remove Speechify and add it again, then reopen this page."
                : "Speechify cannot read the keyboard on this system. Bind “speechify --toggle” to a system shortcut instead.",
          HOTKEYS.map(([key, label, hint]) =>
            shortcut(store, settings, {
              label,
              hint,
              pause: api.pauseShortcuts,
              layout: status.platform !== "macos",
              get: (s) => s.hotkeys[key],
              set: (s, v) => (s.hotkeys[key] = v),
            }),
          ),
        ),
        section("Dictation", "", [
          select(store, settings, {
            label: "Microphone",
            options: [
              ["", "System default"],
              ...status.microphones.map((name): [string, string] => [name, name]),
            ],
            get: (s) => s.microphone,
            set: (s, v) => (s.microphone = v),
          }),
          select(store, settings, {
            label: "Language",
            hint: "Choosing your language is faster and more accurate than detecting it.",
            options: LANGUAGES,
            get: (s) => s.speech.language,
            set: (s, v) => (s.speech.language = v),
          }),
          on({
            label: "Say “press enter” to send",
            hint: "Ending with “press enter” presses Enter after typing.",
            get: (s) => s.press_enter,
            set: (s, v) => (s.press_enter = v),
          }),
          on({
            label: "Learn from my corrections",
            hint: "Words you fix in History, and mistakes the nightly review finds, are added to your dictionary.",
            get: (s) => s.auto_learn,
            set: (s, v) => (s.auto_learn = v),
          }),
        ]),
        section("While dictating", "", [
          on({ label: "Play sounds", get: (s) => s.sounds, set: (s, v) => (s.sounds = v) }),
          on({
            label: "Mute other audio",
            hint: "Mutes the speakers while you speak and restores the sound afterwards.",
            get: (s) => s.mute_while_dictating,
            set: (s, v) => (s.mute_while_dictating = v),
          }),
          on({
            label: "Always show the bar",
            hint: "Otherwise it appears only while you dictate.",
            get: (s) => s.show_bar_always,
            set: (s, v) => (s.show_bar_always = v),
          }),
          on({
            label: "Open at login",
            get: (s) => s.launch_at_login,
            set: (s, v) => (s.launch_at_login = v),
          }),
        ]),
        section(
          "Privacy",
          "Everything stays on this computer unless you choose a remote server in Models.",
          [
            select(store, settings, {
              label: "History",
              hint: "“Don’t keep history” also turns off learning and the nightly review.",
              options: [
                ["keep", "Keep"],
                ["day", "Delete after a day"],
                ["never", "Don't keep history"],
              ],
              get: (s) => s.retention,
              set: (s, v) => (s.retention = v as Settings["retention"]),
            }),
            on({
              label: "Keep recordings",
              hint: "Lets you play dictations back and lets the nightly teacher re-listen.",
              get: (s) => s.keep_audio,
              set: (s, v) => (s.keep_audio = v),
            }),
            select(store, settings, {
              label: "Reviewed recordings",
              hint: "Deleting saves space but stops playback and leaves the recording out of training exports. The text and the review stay.",
              options: [
                ["keep", "Keep"],
                ["week", "Delete a week after review"],
                ["reviewed", "Delete once reviewed"],
              ],
              get: (s) => s.reviewed_audio,
              set: (s, v) => (s.reviewed_audio = v as Settings["reviewed_audio"]),
            }),
          ],
        ),
        section(
          "Diagnostics",
          "Download a support file to inspect yourself or share with an AI assistant. Includes recent app stage logs, version information and sanitized macOS crash stacks. Excludes recordings, dictated text, clipboard contents and credentials. Saved to Downloads; nothing is uploaded.",
          [download, diagnosticStatus],
        ),
        section("Appearance", "", [
          select(store, settings, {
            label: "Theme",
            options: [
              ["system", "Match the system"],
              ["light", "Light"],
              ["dark", "Dark"],
            ],
            get: (s) => s.theme,
            set: (s, v) => (s.theme = v),
          }),
        ]),
        ...(status.updates ? [updatesSection(api)] : []),
        createElement("p", {
          className: "about hint",
          textContent: `Speechify ${status.version} · ${status.platform}`,
        }),
      );
    },
  };
}

function updatesSection(api: Api): HTMLElement {
  const line = createElement("p", { className: "hint", role: "status" });
  const button = createElement("button", { type: "button" });
  const offer = (label: string, primary: boolean, action: () => Promise<void>) => {
    button.textContent = label;
    button.className = primary ? "btn primary" : "btn";
    button.disabled = false;
    button.hidden = false;
    button.onclick = () => void action();
  };
  const check = async () => {
    button.hidden = true;
    line.textContent = "Checking for updates…";
    try {
      const update = await api.checkUpdate();
      if (update) {
        line.textContent = `Speechify ${update.version} is available.`;
        offer("Install and restart", true, install);
      } else {
        line.textContent = "Speechify is up to date.";
        offer("Check again", false, check);
      }
    } catch (error) {
      line.textContent = errorText(error);
      offer("Try again", false, check);
    }
  };
  const install = async () => {
    button.disabled = true;
    line.textContent = "Installing the update. Speechify will restart by itself.";
    try {
      await api.installUpdate();
    } catch (error) {
      line.textContent = errorText(error);
      offer("Try again", false, install);
    }
  };
  void check();
  return section("Updates", "Updates install in place and keep Speechify’s permissions.", [
    line,
    button,
  ]);
}
