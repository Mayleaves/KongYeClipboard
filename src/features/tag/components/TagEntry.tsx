import { convertFileSrc } from "@tauri-apps/api/core";
import { Code, ExternalLink, Eye, EyeOff, File, FileText, Image, Link, LockKeyhole, Pencil, Trash2, Video } from "lucide-react";
import { peekRecentThumb } from "../../../shared/lib/thumbnailCache";
import type { ClipboardEntry } from "../../../shared/types";

const icons = { image: Image, url: Link, code: Code, file: File, video: Video };

interface Props {
  t: (key: string) => string;
  item: ClipboardEntry;
  privacy: "hidden" | "revealed" | "public";
  onAction: (action: "reveal" | "edit" | "open" | "delete" | "paste") => void;
}

function imageSrc(item: ClipboardEntry) {
  if (item.content) return item.content.startsWith("data:") ? item.content : convertFileSrc(item.content);
  return item.preview?.startsWith("data:") ? item.preview : peekRecentThumb(item.id);
}

export function TagEntry({ item, t, privacy, onAction }: Props) {
  const hidden = privacy === "hidden";
  const type = item.content_type;
  const Icon = icons[type as keyof typeof icons] ?? FileText;
  const date = new Date(item.timestamp);
  const src = !hidden && type === "image" ? imageSrc(item) : null;
  const label = t("type_" + type);
  const eyeLabel = t(hidden ? "tag_show" : "tag_hide");
  return (
    <article className="tm-entry">
      <div className="tm-meta">
        <span><Icon size={14} aria-hidden />{label}</span>
        <time>{date.getFullYear()}-{String(date.getMonth()+1).padStart(2, "0")}-{String(date.getDate()).padStart(2, "0")}</time>
        <span>{t("tag_uses").replace("{n}", String(item.use_count || 0))}</span>
      </div>
      {hidden ? (
        <div className="tm-masked"><LockKeyhole size={14} />{t("tag_masked")}</div>
      ) : (
        <button type="button" className="tm-body" onClick={() => onAction("paste")} title={t("tag_paste")}>
          {type === "image" ? (src ? <img src={src} alt={label} loading="lazy" /> : <span className="image-preview-pending" />)
            : <span>{item.preview || item.content}</span>}
        </button>
      )}
      <div className="tm-tools">
        {privacy !== "public" &&
          <button title={eyeLabel} aria-label={eyeLabel} onClick={() => onAction("reveal")}>
            {hidden ? <Eye size={15} /> : <EyeOff size={15} />}
          </button>}
        {!hidden && (type === "text" || type === "code") &&
          <button title={t("edit_item")} aria-label={t("edit_item")} onClick={() => onAction("edit")}><Pencil size={14} /></button>}
        {!hidden &&
          <button title={t("open")} aria-label={t("open")} onClick={() => onAction("open")}><ExternalLink size={14} /></button>}
        <button className="tm-trash" title={t("tag_remove_item")} aria-label={t("tag_remove_item")}
          onClick={() => onAction("delete")}><Trash2 size={14} /></button>
      </div>
    </article>
  );
}
