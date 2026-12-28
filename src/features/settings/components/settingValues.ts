import type { SettingsPanelProps } from "./SettingsPanel";
import { appOptions } from "./settingsCatalog";

type Value = string | number | boolean;
export type SettingValues = Record<string, Value>;

// Compare the controls the user sees, excluding transient UI state such as
// search focus, hotkey recording, installed app discovery and expanded rows.
export function settingValues(p: SettingsPanelProps): SettingValues {
  const raw = p.appSettings;
  return {
    autostart: p.autostartMode ?? "",
    silent_start: p.silentStart, hide_tray_icon: p.hideTrayIcon,
    edge_docking: p.edgeDocking,
    popup_position: p.followCaret ? "follow_caret" : p.followMouse ? "follow_mouse" : "center",
    show_scroll_top_button: p.scrollTopButtonEnabled, tag_manager_enabled: p.tagManagerEnabled,
    sticky_enabled: p.stickyEnabled, sound_enabled: p.soundEnabled, sound_volume: p.soundVolume,
    sound_paste_enabled: p.pasteSoundEnabled,
    persistent: p.persistent, persistent_limit_enabled: p.persistentLimitEnabled,
    persistent_limit: p.persistentLimit, capture_files: p.captureFiles,
    capture_rich_text: p.captureRichText, rich_text_snapshot_preview: p.richTextSnapshotPreview,
    deduplicate: p.deduplicate, auto_hide_tags: p.autoHideTags, pinned_collapsed: p.pinnedCollapsed,
    clean_link_tracking: raw["app.clean_link_tracking"] !== "false",
    merge_pdf_lines: raw["app.merge_pdf_lines"] !== "false",
    paste_method: p.pasteMethod, delete_after_paste: p.deleteAfterPaste,
    move_to_top_after_paste: p.moveToTopAfterPaste, quick_paste_enabled: p.quickPasteEnabled,
    sequential_mode: p.sequentialMode, sequential_hotkey: p.sequentialHotkey,
    rich_paste_hotkey: p.richPasteHotkey, hotkey: p.hotkey, use_win_v_shortcut: p.registryWinVEnabled,
    disable_hotkeys_fullscreen: raw["app.disable_hotkeys_fullscreen"] === "true",
    privacy_protection: p.privacyProtection,
    privacy_protection_kinds: [...p.privacyProtectionKinds].sort().join(","),
    privacy_protection_custom_rules: p.privacyProtectionCustomRules,
    color_mode: p.colorMode, language: p.language, compact_mode: p.compactMode,
    window_shadow_enabled: p.windowShadowEnabled, show_source_app_icon: p.showSourceAppIcon,
    show_type_badge: p.showTypeBadge,
    vibrancy_enabled: p.vibrancyEnabled, clipboard_item_font_size: p.clipboardItemFontSize,
    clipboard_tag_font_size: p.clipboardTagFontSize,
    ...Object.fromEntries(appOptions.map(({key}) => [key, raw["app." + key] || ""]))
  };
}

export function valueLabel(p: SettingsPanelProps, key: string, value: Value) {
  const { t } = p;
  if (typeof value === "boolean") return t(value ? "pref_on" : "pref_off");
  if (value === undefined) return "";
  const text = String(value);
  if (key === "autostart") return text ? t("autostart_" + text) : "";
  if (key === "sound_volume") return text + "%";
  if (key.endsWith("_font_size")) return text + " px";
  if (key === "language") return ({zh: "简体中文", tw: "繁體中文", en: "English"} as Record<string, string>)[text];
  if (key === "color_mode" || key === "popup_position") return t("pref_" + text);
  if (key === "paste_method") return t("paste_method_" + text);
  if (key === "privacy_protection_kinds") {
    return text ? text.split(",").map(kind => t("privacy_kind_" + kind)).join(" / ") : t("not_set");
  }
  if (key === "privacy_protection_custom_rules") {
    const n = text.split("\n").filter(line => line.trim()).length;
    return t("pref_rule_count").replace("{n}", String(n));
  }
  if (appOptions.some(item => item.key === key)) {
    return !text ? t("pref_default") : p.installedApps.find(app => app.value === text)?.label ||
      text.split(/[/\\]/).pop()?.replace(/\.exe$/i, "") || t("pref_changed");
  }
  return text || t("not_set");
}
