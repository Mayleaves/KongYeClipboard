import { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen, emit } from "@tauri-apps/api/event";
import {
  ChevronDown, LayoutGrid, List, PanelLeftClose, PanelLeftOpen, Pencil,
  Plus, Search, Tag, Trash2, X
} from "lucide-react";
import { getTagColor } from "../../../shared/lib/utils";
import { useWideLayout } from "../../../shared/hooks/useWideLayout";
import { useSettingsStore } from "../../../shared/store/settingsStore";
import { hasSensitiveTag } from "../../../shared/store/batchStore";
import type { ClipboardEntry } from "../../../shared/types";
import { useTagLibrary } from "./useTagLibrary";
import { TagEntry } from "./TagEntry";
import TagDialog, { type TagAction } from "./TagDialog";

interface TagManagerProps {
  t: (key: string) => string;
  theme: string;
}

export default function TagManager({ t, theme }: TagManagerProps) {
  const { tags, colors, setColors, active, items, loading, failed, refresh, select } = useTagLibrary();
  const wide = useWideLayout();
  const [collapsed, setCollapsed] = useState(false);
  const [drawer, setDrawer] = useState(false);
  const [search, setSearch] = useState("");
  const [grid, setGrid] = useState(false);
  const [frequent, setFrequent] = useState(false);
  const [dialog, setDialog] = useState<TagAction | null>(null);
  const [revealed, setRevealed] = useState<number | null>(null);
  const [actionFailed, setActionFailed] = useState(false);
  const privacy = useSettingsStore(s => s.privacyProtection);
  const searchRef = useRef<HTMLInputElement>(null);
  const query = search.trim().toLowerCase();
  const matches = tags.filter(tag => tag.name.toLowerCase().includes(query));
  const exact = matches.find(tag => tag.name.toLowerCase() === query);
  const showSidebar = wide ? !collapsed : drawer;
  const selected = tags.find(tag => tag.name === active);
  const sorted = useMemo(() => [...items].sort((a, b) =>
    (frequent ? (b.use_count ?? 0) - (a.use_count ?? 0) : 0) || b.timestamp - a.timestamp), [items, frequent]);

  useEffect(() => {
    if (wide) setDrawer(false);
  }, [wide]);
  useEffect(() => {
    setRevealed(null);
    setActionFailed(false);
  }, [active, privacy]);
  useEffect(() => {
    const off = listen("window-hidden", () => {
      setRevealed(null);
      setDialog(d => d?.kind === "edit" || d?.kind === "delete" || d?.kind === "deleteTag" ? null : d);
      setDrawer(false);
    });
    return () => { void off.then(stop => stop()); };
  }, []);

  const choose = (name: string) => {
    setDrawer(false);
    setSearch("");
    setRevealed(null);
    if (name !== active || failed) void select(name);
  };
  const newTag = () => setDialog({ kind: "new", tag: "", value: search.trim() });
  const colorFor = (name: string) => colors[name] || getTagColor(name, theme);
  const colorRequest = useRef(0);
  const updateColor = async (name: string, color: string) => {
    const request = ++colorRequest.current;
    setColors(old => ({ ...old, [name]: color }));
    try {
      await invoke("set_tag_color", { name, color });
      if (request === colorRequest.current) await emit("tag-colors-updated");
    } catch {
      setActionFailed(true);
      void refresh();
    }
  };
  const useItem = async (item: ClipboardEntry, action: "open" | "paste") => {
    setActionFailed(false);
    try {
      const data = { id: item.id, content: item.content, contentType: item.content_type };
      if (action === "open") await invoke("open_content", data);
      else await invoke("copy_to_clipboard", { ...data, paste: true, deleteAfterUse: false });
    } catch { setActionFailed(true); }
  };
  const picker = active && (
    <label className="tm-swatch" title={t("tag_color")}>
      <i style={{ background: colorFor(active) }} />
      <input type="color" aria-label={t("tag_color")} value={colors[active] || "#6488ab"}
        onChange={event => void updateColor(active, event.target.value)} />
    </label>
  );

  return (
    <div className="tag-library" onMouseDown={e => {
      if ((e.target as Element).closest("input,textarea,button")) void invoke("activate_window_focus").catch(() => {});
    }}>
      {showSidebar && !wide && <button className="tm-backdrop" aria-label={t("close")} onClick={() => setDrawer(false)} />}
      {showSidebar && (
        <aside className="tm-sidebar" aria-label={t("tag_library")}>
          <div className="tm-row">
            <h2>{t("tag_library")}</h2>
            <button title={t("tag_new")} aria-label={t("tag_new")} onClick={newTag}><Plus size={17} /></button>
            <button title={t("collapse")} aria-label={t("collapse")} onClick={() => wide ? setCollapsed(true) : setDrawer(false)}>
              {wide ? <PanelLeftClose size={16} /> : <X size={16} />}
            </button>
          </div>
          <div className="tm-search">
            <Search size={15} />
            <input ref={searchRef} placeholder={t("tag_search")} aria-label={t("tag_search")} value={search}
              onChange={e => setSearch(e.target.value)}
              onKeyDown={e => {
                if (e.key !== "Enter" || !query || e.nativeEvent.isComposing || e.keyCode === 229) return;
                e.preventDefault();
                if (exact) choose(exact.name);
                else newTag();
              }} />
            {search && <button title={t("pref_clear")} onClick={() => { setSearch(""); searchRef.current?.focus(); }}><X size={14} /></button>}
          </div>
          <div className="tm-tags">
            {matches.map(tag => (
              <button key={tag.name} title={tag.name} aria-current={active === tag.name ? "true" : undefined}
                onClick={() => choose(tag.name)}>
                <i style={{ background: colorFor(tag.name) }} />
                <span>{tag.name}</span>
                <small>{tag.count}</small>
              </button>
            ))}
            {query && !exact && <button className="tm-new" onClick={newTag}>
              <Plus size={15} /><span>{t("create_tag_hint").replace("{tag}", () => search.trim())}</span>
            </button>}
            {!tags.length && !query && !loading && <p>{t("no_tags")}</p>}
          </div>
        </aside>
      )}
      <section className="tm-main">
        <div className="tm-row tm-title">
          {wide && collapsed && <button title={t("tag_library")} aria-label={t("tag_library")}
            onClick={() => setCollapsed(false)}><PanelLeftOpen size={16} /></button>}
          {wide && picker}
          {wide ? <h2 title={active ?? undefined}>{active || t("tags")}</h2> :
            <button className="tm-switch" title={t("tag_pick")} aria-label={t("tag_pick")} aria-expanded={drawer}
              onClick={() => setDrawer(!drawer)}>
              <span>{active || t("tag_library")}</span><ChevronDown size={15} />
            </button>}
          {active && <>
            {!wide && picker}
            <button title={t("rename_tag")} aria-label={t("rename_tag")}
              onClick={() => setDialog({ kind: "rename", tag: active, value: active })}><Pencil size={14} /></button>
            <button className="tm-trash" title={t("delete_tag")} aria-label={t("delete_tag")}
              onClick={() => setDialog({ kind: "deleteTag", tag: active, count: selected?.count ?? items.length })}>
              <Trash2 size={15} />
            </button>
          </>}
        </div>
        {active && <div className="tm-row tm-bar">
          <div className="tm-sort" role="group" aria-label={t("sort_by")}>
            <button aria-pressed={!frequent} onClick={() => setFrequent(false)}>{t("recent")}</button>
            <button aria-pressed={frequent} onClick={() => setFrequent(true)}>{t("tag_frequent")}</button>
          </div>
          <button className="tm-add" aria-label={t("add_item")} title={t("add_item")}
            onClick={() => setDialog({ kind: "add", tag: active })}><Plus size={15} /><span>{t("add_item")}</span></button>
          <div className="tm-views">
            <button aria-pressed={!grid} aria-label={t("tag_list_view")} title={t("tag_list_view")} onClick={() => setGrid(false)}>
              <List size={16} />
            </button>
            <button aria-pressed={grid} aria-label={t("tag_grid_view")} title={t("tag_grid_view")} onClick={() => setGrid(true)}>
              <LayoutGrid size={15} />
            </button>
          </div>
        </div>}
        {actionFailed && <div className="tm-error" role="alert">{t("tag_failed")}
          <button aria-label={t("close")} onClick={() => setActionFailed(false)}><X size={14} /></button>
        </div>}
        <div className="tm-scroll" key={active}>
          {failed || loading || !sorted.length ? (
            <div className="tm-empty">
              <Tag size={22} strokeWidth={1.5} />
              <strong>{t(failed ? "tag_failed" : loading ? "processing" : active ? "no_items" : "no_tags")}</strong>
              {failed ? <button onClick={() => void refresh()}>{t("retry")}</button> : !loading && <>
                <p>{t(active ? "tag_empty_hint" : "tag_create_hint")}</p>
                <button className="tm-add" onClick={() => active ? setDialog({ kind: "add", tag: active }) : newTag()}>
                  <Plus size={15} />{t(active ? "add_item" : "tag_new")}
                </button>
              </>}
            </div>
          ) : (
            <div className={grid ? "tm-grid" : "tm-list"}>
              {sorted.map(item => {
                const protectedItem = privacy && hasSensitiveTag(item);
                const hidden = protectedItem && revealed !== item.id;
                return <TagEntry key={item.id} item={item} t={t}
                  privacy={hidden ? "hidden" : protectedItem ? "revealed" : "public"}
                  onAction={action => {
                    if (!active) return;
                    if (action === "reveal") setRevealed(hidden ? item.id : null);
                    else if (action === "delete") setDialog({ kind: "delete", id: item.id, tag: active });
                    else if (!hidden && action === "edit") setDialog({ kind: "edit", id: item.id, tag: active });
                    else if (!hidden && (action === "open" || action === "paste")) void useItem(item, action);
                  }} />;
              })}
            </div>
          )}
        </div>
      </section>
      {dialog && <TagDialog action={dialog} t={t} names={tags.map(tag => tag.name)}
        onClose={() => setDialog(null)}
        onSaved={next => {
          setDialog(null);
          setSearch("");
          setDrawer(false);
          setRevealed(null);
          void refresh(next);
        }} />}
    </div>
  );
}
