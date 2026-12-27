import { useCallback, useEffect, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

type HotkeyMode = "main" | "sequential" | "rich" | "search";

interface UseHotkeyConfigOptions {
  hotkey: string;
  setHotkey: (val: string) => void;
  sequentialHotkey: string;
  setSequentialHotkey: (val: string) => void;
  richPasteHotkey: string;
  setRichPasteHotkey: (val: string) => void;
  searchHotkey: string;
  setSearchHotkey: (val: string) => void;
  sequentialMode: boolean;
  setSequentialModeState: (enabled: boolean) => void;
  isRecording: boolean;
  setIsRecording: (val: boolean) => void;
  isRecordingSequential: boolean;
  setIsRecordingSequential: (val: boolean) => void;
  isRecordingRich: boolean;
  setIsRecordingRich: (val: boolean) => void;
  isRecordingSearch: boolean;
  setIsRecordingSearch: (val: boolean) => void;
  saveAppSetting: (type: string, value: string) => Promise<boolean>;
  t: (key: string) => string;
  pushToast: (msg: string, duration?: number) => number;
}

export const useHotkeyConfig = ({
  hotkey,
  setHotkey,
  sequentialHotkey,
  setSequentialHotkey,
  richPasteHotkey,
  setRichPasteHotkey,
  searchHotkey,
  setSearchHotkey,
  sequentialMode,
  setSequentialModeState,
  isRecording,
  setIsRecording,
  isRecordingSequential,
  setIsRecordingSequential,
  isRecordingRich,
  setIsRecordingRich,
  isRecordingSearch,
  setIsRecordingSearch,
  saveAppSetting,
  t,
  pushToast
}: UseHotkeyConfigOptions) => {
  const checkHotkeyConflict = useCallback(
    (newHotkey: string, mode: HotkeyMode): boolean => {
      if (!newHotkey) return false;

      if (mode === "sequential" && /^ctrl\+[cv]$/i.test(newHotkey)) {
        pushToast(t("queue_reserved_hotkeys"), 5000);
        return true;
      }

      if (newHotkey.toUpperCase() === "CTRL+F") {
        const reservedMsg = t("ctrl_f_reserved") || "Ctrl+F 为内置搜索快捷键，无法绑定";
        pushToast(reservedMsg, 5000);
        return true;
      }

      const conflicts = [];
      if (mode !== "main" && newHotkey === hotkey) conflicts.push(t("global_hotkey"));
      if (mode !== "sequential" && sequentialMode && newHotkey === sequentialHotkey) {
        conflicts.push(t("sequential_paste_hotkey_label"));
      }
      if (mode !== "rich" && newHotkey === richPasteHotkey) {
        conflicts.push(t("rich_paste_hotkey_label"));
      }
      if (mode !== "search" && newHotkey === searchHotkey) {
        conflicts.push(t("search_hotkey_label"));
      }

      if (conflicts.length > 0) {
        const msg = t("hotkey_conflict_toast").replace("{name}", conflicts[0]);
        pushToast(msg, 5000);
        return true;
      }
      return false;
    },
    [hotkey, sequentialMode, sequentialHotkey, richPasteHotkey, searchHotkey, t, pushToast]
  );

  const normalizeHotkey = (hk: string): string => {
    return hk
      .replace("Shift+!", "Shift+1")
      .replace("Shift+@", "Shift+2")
      .replace("Shift+#", "Shift+3")
      .replace("Shift+$", "Shift+4")
      .replace("Shift+%", "Shift+5")
      .replace("Shift+^", "Shift+6")
      .replace("Shift+&", "Shift+7")
      .replace("Shift+*", "Shift+8")
      .replace("Shift+(", "Shift+9")
      .replace("Shift+)", "Shift+0");
  };

  const changingMain = useRef(false);
  const updateHotkey = useCallback(
    async (rawHotkey: string) => {
      if (changingMain.current) return false;
      const newHotkey = normalizeHotkey(rawHotkey);
      changingMain.current = true;
      let attempted = false;
      try {
        if (checkHotkeyConflict(newHotkey, "main")) return false;
        if (newHotkey) {
          const available = await invoke<boolean>("test_hotkey_available", { hotkey: newHotkey });
          if (available === false) throw new Error(newHotkey);
        }
        // The native command changes the active binding before registration
        // can fail. Restore the old binding if registration or saving fails.
        attempted = true;
        await invoke("register_hotkey", { hotkey: newHotkey });
        if (!await saveAppSetting("hotkey", newHotkey)) return false;
        attempted = false;
        setHotkey(newHotkey);
        return true;
      } catch (err) {
        pushToast(t("hotkey_register_failed") + String(err), 5000);
        return false;
      } finally {
        if (attempted) {
          await invoke("register_hotkey", { hotkey }).catch(console.error);
        }
        changingMain.current = false;
        setIsRecording(false);
      }
    },
    [checkHotkeyConflict, hotkey, pushToast, saveAppSetting, setHotkey, setIsRecording, t]
  );

  // These dedicated commands register shortcuts and persist the setting in
  // one operation. Keep the old UI state until Windows accepts the change.
  const changingQueue = useRef(false);
  useEffect(() => {
    const unlisten = listen<string>("sequential-hotkey-changed", ({ payload }) => {
      setSequentialHotkey(payload);
      pushToast(payload ? t("queue_key_changed").replace("{key}", payload) : t("queue_key_unavailable"), 4500);
    });
    return () => { unlisten.then(stop => stop()).catch(console.error); };
  }, [pushToast, setSequentialHotkey, t]);

  const updateSequentialMode = useCallback(async (enabled: boolean) => {
    if (changingQueue.current) return false;
    if (enabled === sequentialMode) return true;
    if (enabled && sequentialHotkey.toUpperCase() !== "ALT+V" &&
        checkHotkeyConflict(sequentialHotkey, "sequential")) return false;
    changingQueue.current = true;
    try {
      const actual = await invoke<string>("set_sequential_mode", { enabled });
      setSequentialHotkey(actual);
      setSequentialModeState(enabled);
      if (enabled && actual.toUpperCase() !== sequentialHotkey.toUpperCase()) {
        pushToast(t("queue_key_fallback").replace("{key}", actual), 4500);
      }
      return true;
    } catch (err) {
      pushToast(t(err === "shortcut_in_use" ? "queue_key_unavailable" : "queue_mode_failed"), 4500);
      return false;
    } finally {
      changingQueue.current = false;
    }
  }, [sequentialMode, sequentialHotkey, checkHotkeyConflict, setSequentialModeState, setSequentialHotkey, pushToast, t]);

  const updateSequentialHotkey = useCallback(
    async (rawHotkey: string) => {
      const newHotkey = normalizeHotkey(rawHotkey);
      if (changingQueue.current || checkHotkeyConflict(newHotkey, "sequential")) {
        setIsRecordingSequential(false);
        return;
      }

      changingQueue.current = true;
      try {
        await invoke("set_sequential_hotkey", { hotkey: newHotkey });
        setSequentialHotkey(newHotkey);
      } catch {
        pushToast(t("queue_key_rejected").replace("{key}", newHotkey), 4500);
      } finally {
        changingQueue.current = false;
        setIsRecordingSequential(false);
      }
    },
    [
      checkHotkeyConflict,
      pushToast,
      t,
      setSequentialHotkey,
      setIsRecordingSequential
    ]
  );

  const updateRichPasteHotkey = useCallback(
    async (rawHotkey: string) => {
      const newHotkey = normalizeHotkey(rawHotkey);
      const hasConflict = checkHotkeyConflict(newHotkey, "rich");
      if (hasConflict) {
        setIsRecordingRich(false);
        return;
      }

      if (newHotkey) {
        try {
          await invoke<boolean>("test_hotkey_available", { hotkey: newHotkey });
        } catch (err) {
          const errorMsg = `❌ ${newHotkey}: ${err || "快捷键被占用"}`;
          pushToast(errorMsg, 5000);
          setIsRecordingRich(false);
          return;
        }
      }

      setRichPasteHotkey(newHotkey);
      saveAppSetting("rich_paste_hotkey", newHotkey);
      await invoke("set_rich_paste_hotkey", { hotkey: newHotkey }).catch(console.error);
      setIsRecordingRich(false);
    },
    [
      checkHotkeyConflict,
      pushToast,
      saveAppSetting,
      setRichPasteHotkey,
      setIsRecordingRich
    ]
  );

  const updateSearchHotkey = useCallback(
    async (rawHotkey: string) => {
      const newHotkey = normalizeHotkey(rawHotkey);
      const hasConflict = checkHotkeyConflict(newHotkey, "search");
      if (hasConflict) {
        setIsRecordingSearch(false);
        return;
      }

      if (newHotkey) {
        try {
          await invoke<boolean>("test_hotkey_available", { hotkey: newHotkey });
        } catch (err) {
          const errorMsg = `❌ ${newHotkey}: ${err || "快捷键被占用"}`;
          pushToast(errorMsg, 5000);
          setIsRecordingSearch(false);
          return;
        }
      }

      setSearchHotkey(newHotkey);
      saveAppSetting("search_hotkey", newHotkey);
      await invoke("set_search_hotkey", { hotkey: newHotkey }).catch(console.error);
      setIsRecordingSearch(false);
    },
    [
      checkHotkeyConflict,
      pushToast,
      saveAppSetting,
      setSearchHotkey,
      setIsRecordingSearch
    ]
  );

  useEffect(() => {
    invoke("set_recording_mode", {
      enabled: isRecording || isRecordingSequential || isRecordingRich
        || isRecordingSearch
    }).catch(console.error);

    if (isRecording || isRecordingSequential || isRecordingRich || isRecordingSearch) {
      const unlisten = listen<string>("hotkey-recorded", (event) => {
        if (isRecording) updateHotkey(event.payload);
        if (isRecordingSequential) updateSequentialHotkey(event.payload);
        if (isRecordingRich) updateRichPasteHotkey(event.payload);
        if (isRecordingSearch) updateSearchHotkey(event.payload);
      });

      const unlistenCancel = listen("recording-cancelled", () => {
        setIsRecording(false);
        setIsRecordingSequential(false);
        setIsRecordingRich(false);
        setIsRecordingSearch(false);
      });

      return () => {
        unlisten.then((f) => f());
        unlistenCancel.then((f) => f());
      };
    }
  }, [
    isRecording,
    isRecordingSequential,
    isRecordingRich,
    isRecordingSearch,
    setIsRecording,
    setIsRecordingSequential,
    setIsRecordingRich,
    setIsRecordingSearch,
    updateHotkey,
    updateSequentialHotkey,
    updateRichPasteHotkey,
    updateSearchHotkey
  ]);

  return {
    checkHotkeyConflict,
    updateHotkey,
    updateSequentialMode,
    updateSequentialHotkey,
    updateRichPasteHotkey,
    updateSearchHotkey
  };
};
