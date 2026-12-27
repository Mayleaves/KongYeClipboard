import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { emit } from "@tauri-apps/api/event";

export type TagAction =
  | { kind: "new" | "rename"; tag: string; value: string }
  | { kind: "add"; tag: string }
  | { kind: "edit" | "delete"; tag: string; id: number }
  | { kind: "deleteTag"; tag: string; count: number };

interface Props {
  t: (key: string) => string;
  action: TagAction;
  names: string[];
  onClose: () => void;
  onSaved: (name: string | null) => void;
}

const titles = {
  new: "tag_new", rename: "rename_tag", add: "add_item", edit: "edit_item",
  delete: "tag_remove_item", deleteTag: "tag_delete_label"
};

export default function TagDialog({ action, names, t, onClose, onSaved }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [value, setValue] = useState("value" in action ? action.value : "");
  const [busy, setBusy] = useState(action.kind === "edit");
  const [failed, setFailed] = useState(false);
  const [readFailed, setReadFailed] = useState(false);
  const { kind, tag } = action;
  const isName = kind === "new" || kind === "rename";
  const deleting = kind === "delete" || kind === "deleteTag";
  const name = value.trim();
  const conflict = isName && names.some(existing => (kind !== "rename" || existing !== tag) &&
    existing.toLowerCase() === name.toLowerCase());
  const disabled = busy || readFailed || (!deleting && !name) || conflict || (kind === "rename" && name === tag);

  useEffect(() => {
    const modal = dialog.current!;
    modal.showModal();
    void invoke("activate_window_focus").catch(() => {});
    const field = modal.querySelector("textarea, input") as HTMLInputElement | HTMLTextAreaElement | null;
    field?.focus();
    field?.select();
    let live = true;
    if (action.kind === "edit") {
      // List previews can be truncated. Never write a shortened preview over the full text.
      void invoke<string>("get_clipboard_content", { id: action.id }).then(content => {
        if (live) setValue(content);
      }).catch(() => { if (live) setReadFailed(true); })
        .finally(() => { if (live) setBusy(false); });
    }
    return () => { live = false; modal.close(); };
  }, [action]);

  async function submit() {
    if (disabled) return;
    setBusy(true);
    setFailed(false);
    try {
      let next: string | null = tag;
      switch (action.kind) {
        case "new":
          await invoke("create_new_tag", { tagName: name });
          next = name;
          break;
        case "rename":
          await invoke("rename_tag_globally", { oldName: tag, newName: name });
          next = name;
          break;
        case "add":
          await invoke("add_manual_item", { content: value, contentType: "text", tags: [tag] });
          break;
        case "edit":
          await invoke("update_item_content", { id: action.id, newContent: value });
          break;
        case "delete":
          await invoke("delete_clipboard_entry", { id: action.id });
          break;
        case "deleteTag":
          await invoke("delete_tag_from_all", { tagName: tag });
          next = null;
          break;
      }
      onSaved(next);
      void emit("clipboard-changed").catch(() => {});
    } catch {
      setBusy(false);
      setFailed(true);
    }
  }

  return (
    <dialog ref={dialog} className="tm-dialog" aria-labelledby="tm-title"
      onCancel={e => { e.preventDefault(); if (!busy) onClose(); }}>
      <form onSubmit={e => { e.preventDefault(); void submit(); }}>
        <h3 id="tm-title">{t(titles[kind]).replace("{name}", () => tag)}</h3>
        {action.kind === "deleteTag" ? <p>{t("tag_delete_warning").replace("{n}", String(action.count))}</p>
          : kind === "delete" ? <p>{t("tag_remove_confirm")}</p>
          : isName ? <input value={value} aria-label={t("new_tag_name")} placeholder={t("new_tag_name")}
            readOnly={busy} onChange={e => setValue(e.target.value)} />
          : <textarea value={value} aria-label={t(titles[kind])} placeholder={t("input_content_placeholder")}
            readOnly={busy || readFailed} onChange={e => setValue(e.target.value)} />}
        {(failed || readFailed || conflict) && <p role="alert">{t(conflict ? "tag_already_exists" : "tag_failed")}</p>}
        <div className="tm-dialog-controls">
          <button type="button" disabled={busy} onClick={onClose}>{t("cancel")}</button>
          <button type="submit" disabled={disabled} className={deleting ? "tm-danger" : "tm-save"}>
            {t(deleting ? "delete" : kind === "new" ? "create_btn" : "save")}
          </button>
        </div>
      </form>
    </dialog>
  );
}
