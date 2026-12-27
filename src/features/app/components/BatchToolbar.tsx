import { createPortal } from "react-dom";
import { invoke } from "@tauri-apps/api/core";
import { Copy, ListPlus, Square, SquareCheck, SquareMinus, Trash2, X } from "lucide-react";
import ConfirmDialog from "../../../shared/components/ConfirmDialog";
import { isSensitiveHiddenEntry, useBatchStore } from "../../../shared/store/batchStore";
import { useHistoryStore } from "../../../shared/store/historyStore";
import { useSettingsStore } from "../../../shared/store/settingsStore";
import WindowWidthButton from "./WindowWidthButton";

interface BatchToolbarProps {
  t: (key: string) => string;
  pushToast: (message: string) => void;
  onSequentialModeChange: (enabled: boolean) => Promise<boolean>;
}

export default function BatchToolbar({ t, pushToast, onSequentialModeChange }: BatchToolbarProps) {
  const { positions, busy, visible, confirming, toggleAll, exit, escape } = useBatchStore();
  const sequential = useSettingsStore(state => state.sequentialMode);
  const history = useHistoryStore(state => state.history);
  const count = positions.size;
  const all = count > 0 && count === visible.length;
  const disabled = busy || !count;
  const selectLabel = t(all ? "batch_none" : "batch_all");
  const queueLabel = t(sequential ? "batch_append" : "batch_enable");
  const SelectIcon = all ? SquareCheck : count ? SquareMinus : Square;
  const pinned = confirming ? history.filter(item => positions.has(item.id) && item.is_pinned).length : 0;
  const message = (key: string, n = count) => t(key).replace("{count}", String(n));

  const perform = async (action: "copy" | "queue" | "delete") => {
    const current = useBatchStore.getState();
    if (!current.active || current.busy || !count || current.positions !== positions ||
        (action === "delete") !== current.confirming) return;
    const itemIds = [...positions.keys()];
    const selected = history.filter(item => positions.has(item.id));
    if (selected.length !== count) return pushToast(t("batch_missing"));
    if (action !== "delete" && selected.some(isSensitiveHiddenEntry)) {
      return pushToast(t("batch_private"));
    }
    if (action !== "delete" && selected.some(item => item.is_external && item.file_preview_exists === false)) {
      return pushToast(t("file_deleted"));
    }

    useBatchStore.setState({ busy: true, confirming: false });
    try {
      if (action === "delete") {
        // Use the single-entry cleanup path for attachments, OCR, preview and queue.
        const removed = new Set<number>();
        for (const id of itemIds) {
          try {
            await invoke("delete_clipboard_entry", { id });
            removed.add(id);
          } catch { /* Keep failed entries selected for retry. */ }
        }
        useHistoryStore.getState().setHistory(rows => rows.filter(row => !removed.has(row.id)));
        if (removed.size < count) return pushToast(message("batch_failed_delete", count - removed.size));
        pushToast(message("batch_deleted"));
      } else if (action === "queue") {
        if (!sequential && !await onSequentialModeChange(true)) return;
        await invoke("append_paste_queue", { itemIds });
        pushToast(message("batch_queued"));
      } else {
        await invoke("copy_clipboard_entries", { itemIds });
        pushToast(message("batch_copied"));
      }
      exit();
    } catch (error) {
      const key = error === "BATCH_INCOMPATIBLE" ? "batch_incompatible"
        : error === "BATCH_FILE_MISSING" ? "file_deleted"
        : error === "BATCH_MISSING" ? "batch_missing" : "batch_failed";
      pushToast(t(key));
    } finally {
      useBatchStore.setState({ busy: false });
    }
  };

  // Use the shell's flex layout so the footer never covers virtual rows or the scrollbar.
  const shell = document.querySelector(".app-container");
  const actions = (
    <div className="batch-actions" role="group" aria-label={message("batch_count")}
      onMouseDown={event => event.stopPropagation()}>
      <button className="btn-icon" title={t("batch_copy_hint")} aria-label={t("copy")}
        disabled={disabled} onClick={() => void perform("copy")}>
        <Copy size={16} />{t("copy")}
      </button>
      <button className="btn-icon" title={queueLabel} aria-label={t("batch_queue")}
        disabled={disabled} onClick={() => void perform("queue")}>
        <ListPlus size={17} />{t("batch_queue")}
      </button>
      <button className="btn-icon batch-delete" title={t("delete")} aria-label={t("delete")}
        disabled={disabled} onClick={() => useBatchStore.setState({ confirming: true })}>
        <Trash2 size={16} />{t("delete")}
      </button>
    </div>
  );

  return (
    <>
      <div className="header-top batch-toolbar" role="group" aria-label={t("batch_select")}>
        <button className="btn-icon batch-all" title={selectLabel} aria-label={selectLabel}
          aria-pressed={all || (count ? "mixed" : false)}
          disabled={busy || !visible.length} onClick={toggleAll}>
          <SelectIcon size={17} /><span>{t(all ? "batch_none" : "batch_select_all_label")}</span>
        </button>
        <span className="batch-count" role="status" title={message("batch_count")}>
          {message("batch_count")}
        </span>
        <WindowWidthButton t={t} pushToast={pushToast} />
        <button className="btn-icon" title={t("batch_exit")} aria-label={t("batch_exit")}
          disabled={busy} onClick={exit}><X size={16} /></button>
      </div>
      {shell ? createPortal(actions, shell) : actions}
      {createPortal(
        <ConfirmDialog
          open={confirming}
          title={message("batch_confirm")}
          message={(pinned ? message("batch_pinned", pinned) : "") + t("batch_irreversible")}
          confirmLabel={t("delete")}
          cancelLabel={t("cancel")}
          onClose={() => { if (useBatchStore.getState().confirming) escape(); }}
          onConfirm={() => void perform("delete")}
        />, document.body)}
    </>
  );
}
