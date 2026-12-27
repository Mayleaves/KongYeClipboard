import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ListX } from "lucide-react";
import { useSettingsStore } from "../../../shared/store/settingsStore";

interface SequentialPasteBarProps {
  t: (key: string) => string;
  pushToast: (message: string) => void;
}

export default function SequentialPasteBar({ t, pushToast }: SequentialPasteBarProps) {
  const hotkey = useSettingsStore(state => state.sequentialHotkey);
  const [count, setCount] = useState<number | null>(null);
  const [clearing, setClearing] = useState(false);
  const revision = useRef(0);

  useEffect(() => {
    let disposed = false;
    const unlisten = listen<number[]>("paste-queue-changed", ({ payload }) => {
      if (disposed) return;
      revision.current++;
      setCount(payload.length);
    });
    // Subscribe first so copying during an initial load cannot lose updates.
    unlisten.then(async () => {
      if (disposed) return;
      const started = revision.current;
      const items = await invoke<number[]>("get_paste_queue");
      if (!disposed && started === revision.current) setCount(items.length);
    }).catch(() => {
      if (!disposed) pushToast(t("queue_sync_failed"));
    });
    return () => {
      disposed = true;
      unlisten.then(stop => stop()).catch(console.error);
    };
  }, [t, pushToast]);

  const clearQueue = async () => {
    setClearing(true);
    const started = revision.current;
    try {
      await invoke("set_paste_queue", { itemIds: [] });
      if (started === revision.current) setCount(0);
    } catch {
      pushToast(t("queue_clear_failed"));
    } finally {
      setClearing(false);
    }
  };

  const compact = hotkey.length > 7;
  return (
    <div className="sequential-bar">
      <span><kbd>Ctrl+C</kbd>{t(compact ? "copy" : "queue_collect")}</span>
      <span className="sequential-count" role="status">
        {t("queue_remaining").replace("{count}", String(count ?? "…"))}
      </span>
      <span className="sequential-target" title={hotkey ? t("queue_hint").replace("{hotkey}", hotkey) : t("queue_key_unavailable")}>
        {hotkey ? <><kbd>{hotkey}</kbd>{t(compact ? "queue_paste_short" : "queue_paste")}</> : t("queue_no_key")}
      </span>
      <button
        className="btn-icon"
        title={t("queue_clear")}
        aria-label={t("queue_clear")}
        disabled={!count || clearing}
        onClick={clearQueue}
      >
        <ListX size={15} />
      </button>
    </div>
  );
}
