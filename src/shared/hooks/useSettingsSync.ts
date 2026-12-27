import { useEffect, useRef } from "react";
import type { Dispatch, SetStateAction } from "react";

interface UseSettingsSyncOptions {
  settingsLoaded: boolean;
  deduplicate: boolean;
  saveAppSetting: (type: string, path: string) => Promise<boolean>;
  captureFiles: boolean;
  captureRichText: boolean;
  persistent: boolean;
  soundVolume: number;
  vibrancyEnabled: boolean;
  stickyEnabled: boolean;
  arrowKeySelection: boolean;
  setIsKeyboardMode: Dispatch<SetStateAction<boolean>>;
  setSelectedIndex: Dispatch<SetStateAction<number>>;
  colorMode: 'dark' | 'light' | 'system';
}

export const useSettingsSync = ({
  settingsLoaded,
  deduplicate,
  saveAppSetting,
  captureFiles,
  captureRichText,
  persistent,
  soundVolume,
  vibrancyEnabled,
  stickyEnabled,
  arrowKeySelection,
  setIsKeyboardMode,
  setSelectedIndex,
  colorMode
}: UseSettingsSyncOptions) => {
  // Loading a profile must not persist legacy fallbacks or overwrite a reset.
  const previous = useRef<Record<string, string> | null>(null);
  useEffect(() => {
    if (!settingsLoaded) {
      previous.current = null;
      return;
    }
    const current = {
      deduplicate: String(deduplicate),
      capture_files: String(captureFiles),
      capture_rich_text: String(captureRichText),
      persistent: String(persistent),
      sound_volume: String(soundVolume),
      vibrancy_enabled: String(vibrancyEnabled),
      color_mode: colorMode,
      sticky_enabled: String(stickyEnabled),
      arrow_key_selection: String(arrowKeySelection)
    };
    const last = previous.current;
    previous.current = current;
    if (!last) return;
    for (const [key, value] of Object.entries(current)) {
      if (value !== last[key]) void saveAppSetting(key, value);
    }
  }, [settingsLoaded, deduplicate, captureFiles, captureRichText, persistent,
    soundVolume, vibrancyEnabled, colorMode, stickyEnabled, arrowKeySelection, saveAppSetting]);

  useEffect(() => {
    if (!settingsLoaded) return;
    if (!arrowKeySelection) {
      setIsKeyboardMode(false);
      setSelectedIndex(0);
    }
  }, [arrowKeySelection, settingsLoaded, setIsKeyboardMode, setSelectedIndex]);
};
