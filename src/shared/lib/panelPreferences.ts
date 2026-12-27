type PanelPreference = "compact_mode" | "window_wide_width" | "window_narrow_width";

const storageKey = (key: PanelPreference) => `KongYeClipboard_${key}`;

export function readPanelPreference(key: PanelPreference) {
  try {
    // Keep previously saved widths and compact mode available after an upgrade.
    return localStorage.getItem(storageKey(key)) ?? localStorage.getItem(`winpaste_${key}`);
  } catch {
    return null;
  }
}

export function savePanelPreference(key: PanelPreference, value: string) {
  try {
    localStorage.setItem(storageKey(key), value);
  } catch { /* WebView2 storage is optional. */ }
}
