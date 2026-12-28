import { createContext, memo, useContext, useEffect, useLayoutEffect, useRef, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";
import { ArrowRight, ChevronRight, ExternalLink, History, Link, Pin, Search, StickyNote, Tag, X } from "lucide-react";
import ClipboardItemActions from "../../clipboard/components/ClipboardItemActions";
import { translations } from "../../../locales";
import { useWideLayout } from "../../../shared/hooks/useWideLayout";
import { useUIStore, type SettingsRoute, type SettingsSection } from "../../../shared/store/uiStore";
import { caption, optionsByKey, settingsCatalog, type SettingOption } from "./settingsCatalog";
import { settingValues, valueLabel } from "./settingValues";
import "../../../styles/components/preferences.css";
import type { Locale } from "../../../shared/types";
import type { AutostartMode } from "../../../shared/store/settingsStore";
import type { DefaultAppsMap, InstalledAppOption } from "../../app/types";
import AppSelectorModal from "./AppSelectorModal";
import UpdateModal from "./UpdateModal";
import type { UpdateModalData } from "../types";
import GeneralSettingsGroup from "./groups/GeneralSettingsGroup";
import ClipboardSettingsGroup from "./groups/ClipboardSettingsGroup";
import AppearanceSettingsGroup from "./groups/AppearanceSettingsGroup";
import DefaultAppsSettingsGroup from "./groups/DefaultAppsSettingsGroup";
import DataSettingsGroup from "./groups/DataSettingsGroup";
import SettingsFooter from "./SettingsFooter";

export interface SettingsPanelProps {
    t: (key: string) => string;
    language: Locale;

    // State
    autostartMode: AutostartMode | null;
    silentStart: boolean;
    persistent: boolean;
    persistentLimitEnabled: boolean;
    persistentLimit: number;
    deduplicate: boolean;
    captureFiles: boolean;
    captureRichText: boolean;
    richTextSnapshotPreview: boolean;
    autoHideTags: boolean;
    pinnedCollapsed: boolean;
    deleteAfterPaste: boolean;
    moveToTopAfterPaste: boolean;
    sequentialMode: boolean;
    quickPasteEnabled: boolean;
    sequentialHotkey: string;
    isRecordingSequential: boolean;
    richPasteHotkey: string;
    isRecordingRich: boolean;
    searchHotkey: string;
    isRecordingSearch: boolean;
    privacyProtection: boolean;
    privacyProtectionKinds: string[];
    setPrivacyProtectionKinds: (val: string[]) => void;
    privacyProtectionCustomRules: string;
    setPrivacyProtectionCustomRules: (val: string) => void;
    hotkey: string;
    showHotkeyHint: boolean;
    winClipboardDisabled: boolean;
    registryWinVEnabled: boolean;
    setRegistryWinVEnabled: (val: boolean) => void;
    showSearchBox: boolean;
    setShowSearchBox: (val: boolean) => void;
    scrollTopButtonEnabled: boolean;
    setScrollTopButtonEnabled: (val: boolean) => void;
    tagManagerEnabled: boolean;
    setTagManagerEnabled: (val: boolean) => void;
    arrowKeySelection: boolean;
    setArrowKeySelection: (val: boolean) => void;
    stickyEnabled: boolean;
    onToggleSticky: (enabled: boolean) => void;
    vibrancyEnabled: boolean;
    setVibrancyEnabled: (val: boolean) => void;
    colorMode: 'dark' | 'light' | 'system';
    setColorMode: (val: 'dark' | 'light' | 'system') => void;

    soundEnabled: boolean;
    setSoundEnabled: (val: boolean) => void;
    soundVolume: number;
    setSoundVolume: (val: number) => void;
    pasteSoundEnabled: boolean;
    setPasteSoundEnabled: (val: boolean) => void;
    pasteMethod: string;
    setPasteMethod: (val: string) => void;
    hideTrayIcon: boolean;
    setHideTrayIcon: (val: boolean) => void;
    edgeDocking: boolean;
    setEdgeDocking: (val: boolean) => void;
    followMouse: boolean;
    setFollowMouse: (val: boolean) => void;
    followCaret: boolean;
    setFollowCaret: (val: boolean) => void;

    installedApps: InstalledAppOption[];
    appSettings: Record<string, string>;
    defaultApps: DefaultAppsMap;
    showAppSelector: string | null;
    dataPath: string;

    // Setters/Actions
    setSilentStart: (val: boolean) => void;
    setPersistent: (val: boolean) => void;
    setPersistentLimitEnabled: (val: boolean) => void;
    setPersistentLimit: (val: number) => void;
    setDeduplicate: (val: boolean) => void;
    setCaptureFiles: (val: boolean) => void;
    setCaptureRichText: (val: boolean) => void;
    setRichTextSnapshotPreview: (val: boolean) => void;
    setAutoHideTags: (val: boolean) => void;
    setPinnedCollapsed: (val: boolean) => void;
    setDeleteAfterPaste: (val: boolean) => void;
    setMoveToTopAfterPaste: (val: boolean) => void;
    saveAppSetting: (key: string, val: string) => Promise<boolean>;
    setSequentialModeState: (val: boolean) => void;
    setQuickPasteEnabled: (val: boolean) => void;
    setIsRecordingSequential: (val: boolean) => void;
    updateSequentialHotkey: (key: string) => void;
    setIsRecordingRich: (val: boolean) => void;
    updateRichPasteHotkey: (key: string) => void;
    setIsRecordingSearch: (val: boolean) => void;
    updateSearchHotkey: (key: string) => void;
    setPrivacyProtection: (val: boolean) => void;
    setShowHotkeyHint: (val: boolean) => void;
    setIsRecording: (val: boolean) => void;
    isRecording: boolean;
    hotkeyParts: string[];
    updateHotkey: (key: string) => Promise<boolean>;
    setWinClipboardDisabled: (val: boolean) => void;

    setLanguage: (val: Locale) => void;
    windowShadowEnabled: boolean;
    setWindowShadowEnabled: (val: boolean) => void;
    showSourceAppIcon: boolean;
    setShowSourceAppIcon: (val: boolean) => void;
    showTypeBadge: boolean;
    setShowTypeBadge: (val: boolean) => void;

    compactMode: boolean;
    setCompactMode: (val: boolean) => void;
    checkHotkeyConflict: (newHotkey: string, mode: 'main' | 'sequential' | 'rich' | 'search') => boolean;

    setShowAppSelector: (val: string | null) => void;
    handleResetSettings: () => void;
    
    clipboardItemFontSize: number;
    setClipboardItemFontSize: (val: number) => void;
    clipboardTagFontSize: number;
    setClipboardTagFontSize: (val: number) => void;
}

const clipboardPages = ["history", "paste", "shortcuts", "privacy"] as const;
const appPages = ["appearance", "general", "apps", "data"] as const;
const searchAliases: Record<string, string> = {
    autostart: "普通自启 管理员自启 开机启动 一般自啟 管理員自啟 系統管理員 自動啟動 startup standard administrator",
    deduplicate: "去重 除重 去除重複",
    sequential_mode: "入队 排队 連續複製 入列 FIFO",
    quick_paste_enabled: "数字快贴 快速粘贴 快算粘贴",
    disable_hotkeys_fullscreen: "游戏 遊戲",
    compact_mode: "紧凑 精简 紧密",
    show_type_badge: "类型标签 类型图标 類型標籤 類型圖示 badge",
    move_to_top_after_paste: "粘贴后移到最前 置顶 取消置顶 釘選 移到第一条",
    privacy_protection: "隐私打码 密码 脱敏 遮罩",
    popup_position: "跟随鼠标 光标 居中 游標",
    persistent_limit: "数量 上限 条数",
    data_path: "数据管理 路径 目录 储存位置",
    color_mode: "夜间 白天 黑暗 主题 深色 淺色",
};

interface Change { before: string; after: string; }
const SettingsLanguage = createContext<Locale>("zh");

function Comparison({ change }: { change: Change }) {
    return <span className="pref-comparison">
        {change.before && <><span>{change.before}</span><ArrowRight size={12} aria-hidden /></>}
        <strong>{change.after}</strong>
    </span>;
}

const moveActions = [
    [Link, "open_link"], [StickyNote, "pin_to_desktop"], [ExternalLink, "open"], [Pin, "pin"], [Tag, "tags"]
] as const;

function LabelWithHint({hintKey}: {hintKey: string}) {
    const language = useContext(SettingsLanguage);
    const item = optionsByKey.get(hintKey);
    if (!item) return null;
    return <span className="item-label-group">
        <span id={"setting-title-" + hintKey} className="item-label">{caption(item.label, language)}</span>
        <span id={"setting-help-" + hintKey} className="hint">
            {hintKey === "move_to_top_after_paste" && (
                <ClipboardItemActions legend>
                    {moveActions.map(([Icon, key]) => (
                        <span className="move-action-icon" key={key} role="img" aria-label={translations[language][key]}>
                            <Icon size={key === "open_link" ? 13 : 12} aria-hidden />
                        </span>
                    ))}
                </ClipboardItemActions>
            )}
            {caption(item.hint, language)}
        </span>
    </span>;
}

const SettingsPanel = (props: SettingsPanelProps) => {
    const { t, language, installedApps, showAppSelector } = props;
    const wide = useWideLayout();
    const route = useUIStore(s => s.settingsRoute);
    const { page, target } = route;
    const showNavigation = wide || page === "home";
    // Keep the route unchanged when resizing. The first pane is a default, not a navigation action.
    const detail = wide && page === "home" ? clipboardPages[0] : page;
    const visit = useUIStore(s => s.visitSettings);
    const [query, setQuery] = useState("");
    const [appVersion, setAppVersion] = useState("");
    const [updateStatus, setUpdateStatus] = useState("");
    const [updateModalData, setUpdateModalData] = useState<UpdateModalData | null>(null);
    const [privacyKindsOpen, setPrivacyKindsOpen] = useState(false);
    const [privacyRulesOpen, setPrivacyRulesOpen] = useState(false);
    const index = useRef<HTMLDivElement>(null);
    const body = useRef<HTMLDivElement>(null);
    const input = useRef<HTMLInputElement>(null);
    const homeScroll = useRef(0);
    // The original section and a changed item can belong to the same page.
    // Save the position for each visit so returning to one cannot move the other.
    const detailScroll = useRef(new WeakMap<SettingsRoute, {top: number; destination?: string}>());
    const search = query.toLowerCase().trim();
    // This snapshot lives only while the settings panel is mounted.
    const [initial] = useState(() => settingValues(props));
    // Windows can finish querying startup after the settings page opens.
    const initialStartup = useRef(props.autostartMode);
    useLayoutEffect(() => {
        initialStartup.current ??= props.autostartMode;
    }, [props.autostartMode]);
    const current = settingValues(props);
    const changes = new Map<string, Change>();
    for (const {key} of settingsCatalog) {
        if (key === "autostart" && !props.autostartMode) continue;
        const original = key === "autostart" ? initialStartup.current : initial[key];
        if (original == null || original === current[key]) continue;
        const before = valueLabel(props, key, original);
        const after = valueLabel(props, key, current[key]);
        changes.set(key, before === after
            ? {before: "", after: t(key === "privacy_protection_custom_rules" ? "pref_rules_changed" : "pref_changed")}
            : {before, after});
    }

    useEffect(() => {
        getVersion().then(setAppVersion).catch(() => {});
    }, []);
    const needsStorage = target?.startsWith("persistent_limit") && !props.persistent;
    const needsLimit = target === "persistent_limit" && props.persistent && !props.persistentLimitEnabled;
    const destination = needsStorage ? "persistent" : needsLimit ? "persistent_limit_enabled" : target;
    useLayoutEffect(() => {
        useUIStore.setState({ settingsChangeCount: changes.size });
    }, [changes.size]);
    useLayoutEffect(() => {
        const pane = wide ? index.current : index.current?.closest("main");
        if (!pane) return;
        pane.scrollTop = homeScroll.current;
        const remember = () => { homeScroll.current = pane.scrollTop; };
        pane.addEventListener("scroll", remember);
        return () => pane.removeEventListener("scroll", remember);
    }, [showNavigation, wide, search]);

    const revealOption = (key: string) => {
        const row = body.current?.querySelector<HTMLElement>('[data-setting="' + key + '"]');
        if (!row) return;
        if (row.tabIndex < 0) row.tabIndex = -1;
        row.focus({preventScroll: true});
        row.animate([{backgroundColor: "rgba(48, 150, 232, .2)"}, {backgroundColor: "transparent"}], 1800);
        row.scrollIntoView({block: "center"});
    };
    useLayoutEffect(() => {
        const pane = wide ? body.current : body.current?.closest("main");
        if (!pane) return;
        const saved = detailScroll.current.get(route);
        pane.scrollTop = saved?.top ?? 0;
        if (destination && destination !== saved?.destination) revealOption(destination);
        const position = { top: pane.scrollTop, destination };
        detailScroll.current.set(route, position);
        const remember = () => { position.top = pane.scrollTop; };
        pane.addEventListener("scroll", remember);
        return () => pane.removeEventListener("scroll", remember);
    }, [route, destination, wide]);
    useEffect(() => {
        return () => { void invoke("set_search_focused", {focused: false}).catch(() => {}); };
    }, [page]);

    const results = search ? settingsCatalog.filter(option => {
        const value = valueLabel(props, option.key, current[option.key]);
        const keywords = [caption(option.label, language), caption(option.hint, language), searchAliases[option.key],
            option.key === "move_to_top_after_paste" ? moveActions.map(([, key]) => t(key)).join(" ") : "",
            t("pref_" + option.section), option.key.replace(/_/g, " "), value].join(" ").toLowerCase();
        return search.split(/\s+/).every(word => keywords.includes(word));
    }) : [];
    const openItem = ({ key, section }: SettingOption) => {
        if (key === "privacy_protection_kinds") setPrivacyKindsOpen(true);
        if (key === "privacy_protection_custom_rules") setPrivacyRulesOpen(true);
        visit(section, key);
    };
    const sections = (items: readonly SettingsSection[]) => (
        <div className="pref-list">
            {items.map(section => {
                const note = section === "shortcuts" && !props.hotkey
                    ? t("pref_hotkey_none") : t("pref_" + section + "_note").replace("{key}", props.hotkey);
                return <button key={section} className="setting-item pref-section" data-section={section}
                    aria-current={wide && detail === section ? "page" : undefined}
                    title={wide ? note : undefined}
                    onClick={() => visit(section)}>
                    <span className="item-label-group">
                        <span className="item-label">{t("pref_" + section)}</span>
                        <span className="hint">{note}</span>
                    </span>
                    <ChevronRight size={15} aria-hidden />
                </button>;
            })}
        </div>
    );

    const itemButton = (item: SettingOption, change?: Change) => {
        return <button key={item.key} className="pref-row pref-result" data-option={item.key}
            aria-current={wide && !change && target === item.key ? "true" : undefined}
            onClick={() => openItem(item)}>
            <span className="pref-label">
                <small>{t("pref_" + item.section)}</small>
                <strong>{caption(item.label, language)}</strong>
                {change ? <Comparison change={change} /> : <small>{caption(item.hint, language)}</small>}
            </span>
            <ChevronRight size={15} />
        </button>;
    };

    return (
        <SettingsLanguage.Provider value={language}>
            <div className="preferences"
                onFocusCapture={e => {
                    if (e.target.matches('textarea, input:not([type]), input[type="number"]')) {
                        void invoke("set_search_focused", {focused:true}).catch(() => {});
                    }
                }}
                onBlurCapture={e => {
                    if (e.target.matches('textarea, input:not([type]), input[type="number"]')) {
                        void invoke("set_search_focused", {focused:false}).catch(() => {});
                    }
                }}>
                {showNavigation && <nav className="pref-navigation" aria-label={t("settings")}>
                    <div className="pref-search">
                        <Search size={15} />
                        <input ref={input} placeholder={t("pref_search")} aria-label={t("pref_search")}
                            value={query} onChange={event => { setQuery(event.target.value); homeScroll.current = 0; }}
                            onMouseDown={() => void invoke("activate_window_focus").catch(() => {})}
                            onKeyDown={event => {
                                if (event.key === "Enter" && !event.nativeEvent.isComposing && event.keyCode !== 229 && results.length) {
                                    event.preventDefault();
                                    openItem(results[0]);
                                }
                            }} />
                        {query && <button aria-label={t("pref_clear")} onClick={() => {setQuery(""); input.current?.focus();}}><X size={15} /></button>}
                    </div>
                    <div className="pref-index" ref={index}>
                        {search ? (results.length ? <div className="pref-list">{results.map(item => itemButton(item))}</div> :
                            <div className="pref-empty"><Search size={24} /><strong>{t("pref_no_results")}</strong><p>{t("pref_try")}</p></div>) : <>
                            <h3 className="settings-subtitle">{t("pref_clip")}</h3>
                            {sections(clipboardPages)}
                            <h3 className="settings-subtitle">{t("pref_app")}</h3>
                            {sections(appPages)}
                            <SettingsFooter t={t} appVersion={appVersion} updateStatus={updateStatus}
                                setUpdateStatus={setUpdateStatus} setUpdateModalData={setUpdateModalData} />
                        </>}
                    </div>
                </nav>}
                {detail !== "home" && <section className="pref-detail" aria-label={t("pref_" + detail)}>
                    {wide && <h2 className="pref-detail-title">{t("pref_" + detail)}</h2>}
                    <div className="pref-body" ref={body}>
                        {detail === "changes" && (changes.size ? <>
                            <p className="pref-caption">{t("pref_summary")}</p>
                            <div className="pref-list">{settingsCatalog.filter(item => changes.has(item.key)).map(item => itemButton(item, changes.get(item.key)))}</div>
                        </> : <div className="pref-empty">
                            <History size={24} /><strong>{t("pref_none")}</strong><p>{t("pref_explain")}</p>
                        </div>)}
                        {detail === "general" && <GeneralSettingsGroup {...props} LabelWithHint={LabelWithHint} />}
                        {(needsStorage || needsLimit) && <p className="pref-caption" role="status">{t(needsStorage ? "pref_need_history" : "pref_need_limit")}</p>}
                        {detail === "appearance" && <AppearanceSettingsGroup {...props} LabelWithHint={LabelWithHint} />}
                        {(detail === "history" || detail === "paste" || detail === "shortcuts" || detail === "privacy") &&
                            <ClipboardSettingsGroup {...props} section={detail} LabelWithHint={LabelWithHint}
                                privacyKindsOpen={privacyKindsOpen} setPrivacyKindsOpen={setPrivacyKindsOpen}
                                privacyRulesOpen={privacyRulesOpen} setPrivacyRulesOpen={setPrivacyRulesOpen} />}
                        {detail === "apps" && <DefaultAppsSettingsGroup {...props} />}
                        {detail === "data" && <DataSettingsGroup {...props} LabelWithHint={LabelWithHint} />}
                    </div>
                </section>}
            </div>
            <AppSelectorModal show={showAppSelector} installedApps={installedApps}
                current={showAppSelector ? props.appSettings["app." + showAppSelector] || "" : ""}
                systemApp={showAppSelector ? props.defaultApps[showAppSelector] : undefined}
                kind={showAppSelector ? caption(optionsByKey.get(showAppSelector)!.label, language) : ""}
                t={t} onClose={() => props.setShowAppSelector(null)} onSave={props.saveAppSetting} />
            <UpdateModal data={updateModalData} t={t} onClose={() => setUpdateModalData(null)} setUpdateStatus={setUpdateStatus} />
        </SettingsLanguage.Provider>
    );
};

export default memo(SettingsPanel);
