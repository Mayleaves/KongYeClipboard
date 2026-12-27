import { useCallback, useEffect } from "react";
import type { RefObject } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  ChevronLeft,
  History,
  ListChecks,
  ListOrdered,
  Pin,
  PinOff,
  Search,
  Settings as SettingsIcon,
  Tag,
  Trash2,
  X
} from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { getTagColor } from "../../../shared/lib/utils";
import { useHistoryStore } from "../../../shared/store/historyStore";
import { useUIStore } from "../../../shared/store/uiStore";
import { useSettingsStore } from "../../../shared/store/settingsStore";
import TypeFilterBar from "./TypeFilterBar";
import SequentialPasteBar from "./SequentialPasteBar";
import BatchToolbar from "./BatchToolbar";
import WindowWidthButton from "./WindowWidthButton";
import { useWideLayout } from "../../../shared/hooks/useWideLayout";
import { useBatchStore } from "../../../shared/store/batchStore";

interface AppHeaderProps {
  t: (key: string) => string;
  searchInputRef: RefObject<HTMLInputElement | null>;
  allTags: string[];
  clearHistory: () => void;
  onSequentialModeChange: (enabled: boolean) => Promise<boolean>;
  pushToast: (message: string) => void;
}

const AppHeader = ({
  t,
  searchInputRef,
  allTags,
  clearHistory,
  onSequentialModeChange,
  pushToast,
}: AppHeaderProps) => {
  const sequentialMode = useSettingsStore(state => state.sequentialMode);
  const settingsLoaded = useSettingsStore(state => state.settingsLoaded);
  const selecting = useBatchStore(state => state.active);
  const wide = useWideLayout();
  const enterSelection = useBatchStore(state => state.enter);
  const {
    showSettings,
    setShowSettings,
    settingsPage,
    settingsChangeCount,
    backSettings,
    visitSettings,
    showTagManager,
    setShowTagManager,
    tagManagerEnabled,
    isWindowPinned,
    setIsWindowPinned,
    showSearchBox,
  } = useUIStore();

  const {
    search,
    typeFilter,
    setSearch,
    setIsComposing,
    showTagFilter,
    setShowTagFilter,
    searchIsFocused,
    setSearchIsFocused,
    setEditingTagsId
  } = useHistoryStore();

  const handleMouseDown = useCallback((e: React.MouseEvent) => {
    if (!(e.target as HTMLElement).closest('button, input, select, textarea, .modal-overlay')) {
      getCurrentWindow().startDragging().catch(console.error);
    }
  }, []);

  useEffect(() => {
    if (!sequentialMode) return;
    // The target app normally has focus when a sequential paste fails.
    // Keep the notice until the user reopens the clipboard.
    let pending = false;
    const showError = () => {
      if (!pending) return;
      pending = false;
      pushToast(t("queue_paste_failed"));
    };
    const unlistenError = listen("paste-queue-error", async () => {
      pending = true;
      if (await getCurrentWindow().isVisible().catch(() => true)) showError();
    });
    const unlistenShown = listen("window-shown", showError);
    return () => {
      pending = false;
      unlistenError.then(stop => stop());
      unlistenShown.then(stop => stop());
    };
  }, [sequentialMode, pushToast, t]);

  return (
  <header className={selecting ? "batch-header" : showSettings ? "preferences-header" :
    showTagManager ? "tag-header" : "history-header"} onMouseDown={handleMouseDown}>
    {selecting ? (
      <BatchToolbar t={t} pushToast={pushToast} onSequentialModeChange={onSequentialModeChange} />
    ) : (
      <div className="header-top">
        <div className="header-leading">
          {(showSettings || showTagManager) && (
            <button className="btn-icon" aria-label={t("pref_back")} title={t("pref_back")} onClick={() => {
              if (showTagManager) setShowTagManager(false);
              else backSettings();
            }}>
              <ChevronLeft size={18} />
            </button>
          )}
          <div className="header-drag-region" style={{ flex: 1, alignSelf: 'stretch' }}>
            <span className="header-title">
              {showTagManager && tagManagerEnabled
                  ? (t('tag_manager') || '标签管理')
                  : showSettings
                    ? t(wide || settingsPage === "home" ? "settings" : "pref_" + settingsPage)
                    : wide ? t('history_title') : ''}
            </span>
          </div>
        </div>
        <div className="header-actions">
          {showSettings && settingsPage !== "changes" && (
            <button className="btn-icon settings-changes-link" title={t("pref_changes")} aria-label={t("pref_changes")}
              onClick={() => visitSettings("changes")}>
              <History size={15} />
              <span>{t("pref_changes")}</span>
              {settingsChangeCount > 0 && <b>{settingsChangeCount}</b>}
            </button>
          )}
          <button
            className={`btn-icon ${isWindowPinned ? 'active' : ''}`}
            title={t('pin')}
            onClick={() => {
              const newVal = !isWindowPinned;
              setIsWindowPinned(newVal);
              invoke("set_window_pinned", { pinned: newVal }).catch(console.error);
            }}
          >
            {isWindowPinned ? <PinOff size={16} /> : <Pin size={16} />}
          </button>

          {!showSettings && !showTagManager && (
            <>
              <button
                className={`btn-icon ${sequentialMode ? 'active' : ''}`}
                title={t('sequential_paste_mode')}
                aria-label={t('sequential_paste_mode')}
                aria-pressed={sequentialMode}
                disabled={!settingsLoaded}
                onClick={() => onSequentialModeChange(!sequentialMode)}
              >
                <ListOrdered size={16} />
              </button>
              <button className="btn-icon" title={t('batch_select')} aria-label={t('batch_select')}
                disabled={!settingsLoaded} onClick={enterSelection}>
                <ListChecks size={16} />
              </button>
              {tagManagerEnabled && (
                <button className="btn-icon" title={t('tag_manager') || '标签管理'} onClick={() => setShowTagManager(true)}>
                  <Tag size={16} />
                </button>
              )}
              <button className="btn-icon clear-history" title={t('clear_history')} onClick={clearHistory}>
                <Trash2 size={16} />
              </button>
              <button className="btn-icon" title={t('settings')} onClick={() => setShowSettings(true)}>
                <SettingsIcon size={16} />
              </button>
            </>
          )}
          <WindowWidthButton t={t} pushToast={pushToast} />
          <button className="btn-icon" title={t('hide')} onClick={async () => {
            invoke("hide_window_cmd").catch(console.error);
          }}>
            <X size={16} />
          </button>
        </div>
      </div>

    )}
    {sequentialMode && !showSettings && !showTagManager && !selecting && (
      <SequentialPasteBar t={t} pushToast={pushToast} />
    )}

    {!showSettings && !showTagManager && (
      <AnimatePresence>
        {(showSearchBox || typeFilter !== null || search.trim().length > 0) && (
          <motion.div
            initial={{ height: 0, opacity: 0, overflow: 'hidden' }}
            animate={{
              height: "auto",
              opacity: 1,
              transitionEnd: { overflow: "visible" }
            }}
            exit={{ height: 0, opacity: 0, overflow: 'hidden' }}
            transition={{ duration: 0.2, ease: "easeOut" }}
            style={{ flexShrink: 0 }}
          >
            <div className="search-container">
              <div style={{ position: 'relative' }}>
                <Search size={14} className="search-icon" />
                <input
                  ref={searchInputRef}
                  type="text"
                  className={`search-input ${showTagFilter && allTags.length > 0 && search.trim() === "" ? 'dropdown-open' : ''}`}
                  placeholder={t('search_placeholder')}
                  value={search}
                  onCompositionStart={() => setIsComposing(true)}
                  onCompositionEnd={(e) => {
                    setIsComposing(false);
                    setSearch((e.target as HTMLInputElement).value);
                  }}
                  onChange={(e) => {
                    setSearch(e.target.value);
                  }}
                  onMouseDown={() => {
                    invoke("activate_window_focus").catch(console.error);
                  }}
                  onClick={() => { setShowTagFilter(true); setEditingTagsId(null); }}
                  onFocus={() => {
                    invoke("activate_window_focus").catch(console.error);
                    invoke("set_search_focused", { focused: true }).catch(console.error);
                    setShowTagFilter(true);
                    setSearchIsFocused(true);
                    setEditingTagsId(null);
                  }}
                  onBlur={() => {
                    invoke("set_search_focused", { focused: false }).catch(console.error);
                    setTimeout(() => {
                      setShowTagFilter(false);
                      setSearchIsFocused(false);
                    }, 200);
                  }}
                />
                {showTagFilter && searchIsFocused && allTags.length > 0 && search.trim() === "" && (
                  <motion.div
                    className="tags-dropdown"
                    initial={{ opacity: 0, y: -10 }}
                    animate={{ opacity: 1, y: 0 }}
                    exit={{ opacity: 0, y: -10 }}
                    transition={{ duration: 0.15, delay: 0.15, ease: "easeOut" }}
                  >
                    <div className="tags-label">{t('tags') || "Tags"}</div>
                    <div className="tags-list">
                      {allTags.map(tag => (
                        <span
                          className="tag-chip"
                          key={tag}
                          onMouseDown={(e) => {
                            e.preventDefault();
                            e.stopPropagation();
                            setSearch("tag:" + tag);
                            setShowTagFilter(false);
                          }}
                          data-tag={tag}
                          style={{ background: getTagColor(tag, "fluent") }}
                        >
                          {tag}
                        </span>
                      ))}
                    </div>
                  </motion.div>
                )}
              </div>
              <TypeFilterBar t={t} />
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    )}
  </header>
);
};

export default AppHeader;
