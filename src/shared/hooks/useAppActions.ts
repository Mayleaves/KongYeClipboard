import { invoke } from "@tauri-apps/api/core";
import { savePanelPreference } from "../lib/panelPreferences";
import type { ConfirmOption } from "../types";
import { useSettingsStore } from "../store/settingsStore";
interface UseAppActionsProps {
  t: (key: string) => string;
  flushSettings: () => Promise<unknown>;
  openConfirm: (opts: {
    title: string;
    message?: string;
    options?: ConfirmOption[];
    onConfirm: (selectedId?: string) => void;
  }) => void;
  closeConfirm: () => void;
  pushToast: (msg: string, duration?: number) => number;
}

export const useAppActions = ({
  t,
  flushSettings,
  openConfirm,
  closeConfirm,
  pushToast
}: UseAppActionsProps) => {

  const handleResetSettings = () => {
    let confirmed = false;
    openConfirm({
      title: t('reset_settings'),
      message: t('reset_confirm'),
      onConfirm: async () => {
        if (confirmed) return;
        confirmed = true;
        try {
          // Finish queued edits before replacing the settings in one operation.
          await flushSettings();
          await invoke("reset_settings");
          try {
            const fresh = await invoke<Record<string, string>>("get_settings");
            useSettingsStore.getState().setAppSettings(fresh);
            savePanelPreference("compact_mode", fresh["app.compact_mode"] ?? "false");
          } catch (refreshErr) {
            console.error("Failed to refresh settings snapshot after reset:", refreshErr);
          }
          closeConfirm();
          // Keep the WebView alive until the restart command reaches Tauri.
          await invoke("relaunch").catch(() => window.location.reload());
        } catch (err) {
          console.error("Reset failed:", err);
          pushToast(t("reset_failed"));
          closeConfirm();
        }
      }
    });
  };

  return { handleResetSettings };
};
