import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { ConfirmOption } from "../types";
import { useSettingsStore } from "../store/settingsStore";
interface UseAppActionsProps {
  t: (key: string) => string;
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
  openConfirm,
  closeConfirm,
  pushToast
}: UseAppActionsProps) => {

  const handleResetSettings = () => {
    openConfirm({
      title: t('reset_settings'),
      message: t('reset_confirm'),
      onConfirm: async () => {
        try {
          await invoke("reset_settings");
          // Refresh the raw settings snapshot so panels reading app.* keys
          // (e.g. 默认打开程序) don't show stale values if the relaunch
          // below is blocked or fails while the process keeps running.
          try {
            const fresh = await invoke<Record<string, string>>("get_settings");
            useSettingsStore.getState().setAppSettings(fresh);
          } catch (refreshErr) {
            console.error("Failed to refresh settings snapshot after reset:", refreshErr);
          }
          closeConfirm();
          pushToast("Settings reset successfully");
          setTimeout(() => {
            getCurrentWindow().close();
            invoke("relaunch").catch(console.error);
          }, 500);
        } catch (err) {
          console.error("Reset failed:", err);
          pushToast("Failed to reset settings");
          closeConfirm();
        }
      }
    });
  };

  return { handleResetSettings };
};
