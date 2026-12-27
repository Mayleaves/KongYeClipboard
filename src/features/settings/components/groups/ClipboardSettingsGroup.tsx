import { useEffect, useState } from "react";
import type { ComponentType, ReactNode } from "react";
import { emitTo } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import { ask } from "@tauri-apps/plugin-dialog";
import { ChevronDown, ChevronRight } from "lucide-react";
import { useSettingsStore } from "../../../../shared/store/settingsStore";
import { caption } from "../settingsCatalog";
import SettingsSelect from "../SettingsSelect";
import { SettingSwitch } from "./GeneralSettingsGroup";
import "./ClipboardOptions.css";

interface LabelWithHintProps {
    hintKey: string;
}

interface ClipboardSettingsGroupProps {
    t: (key: string) => string;
    section: "history" | "paste" | "shortcuts" | "privacy";
    LabelWithHint: ComponentType<LabelWithHintProps>;
    persistent: boolean;
    setPersistent: (val: boolean) => void;
    persistentLimitEnabled: boolean;
    setPersistentLimitEnabled: (val: boolean) => void;
    persistentLimit: number;
    setPersistentLimit: (val: number) => void;
    saveAppSetting: (key: string, val: string) => Promise<boolean>;
    deduplicate: boolean;
    setDeduplicate: (val: boolean) => void;
    captureFiles: boolean;
    setCaptureFiles: (val: boolean) => void;
    captureRichText: boolean;
    setCaptureRichText: (val: boolean) => void;
    richTextSnapshotPreview: boolean;
    setRichTextSnapshotPreview: (val: boolean) => void;
    autoHideTags: boolean;
    setAutoHideTags: (val: boolean) => void;
    pinnedCollapsed: boolean;
    setPinnedCollapsed: (val: boolean) => void;
    richPasteHotkey: string;
    isRecordingRich: boolean;
    setIsRecordingRich: (val: boolean) => void;
    updateRichPasteHotkey: (key: string) => void;
    searchHotkey: string;
    isRecordingSearch: boolean;
    setIsRecordingSearch: (val: boolean) => void;
    updateSearchHotkey: (key: string) => void;
    deleteAfterPaste: boolean;
    setDeleteAfterPaste: (val: boolean) => void;
    moveToTopAfterPaste: boolean;
    setMoveToTopAfterPaste: (val: boolean) => void;
    pasteMethod: string;
    setPasteMethod: (val: string) => void;
    sequentialMode: boolean;
    setSequentialModeState: (val: boolean) => void;
    quickPasteEnabled: boolean;
    setQuickPasteEnabled: (val: boolean) => void;
    sequentialHotkey: string;
    isRecordingSequential: boolean;
    setIsRecordingSequential: (val: boolean) => void;
    updateSequentialHotkey: (key: string) => void;
    checkHotkeyConflict: (newHotkey: string, mode: 'main' | 'sequential' | 'rich' | 'search') => boolean;
    privacyProtection: boolean;
    setPrivacyProtection: (val: boolean) => void;
    privacyProtectionKinds: string[];
    setPrivacyProtectionKinds: (val: string[]) => void;
    privacyProtectionCustomRules: string;
    setPrivacyProtectionCustomRules: (val: string) => void;
    privacyKindsOpen: boolean;
    setPrivacyKindsOpen: (val: boolean) => void;
    privacyRulesOpen: boolean;
    setPrivacyRulesOpen: (val: boolean) => void;
    registryWinVEnabled: boolean;
    setRegistryWinVEnabled: (val: boolean) => void;
    isRecording: boolean;
    setIsRecording: (val: boolean) => void;
    hotkeyParts: string[];
    updateHotkey: (key: string) => Promise<boolean>;
    hotkey: string;
    appSettings: Record<string, string>;
}

const settingLabels = (key: string) => ({
    "aria-labelledby": `setting-title-${key}`,
    "aria-describedby": `setting-help-${key}`
});

const ClipboardSettingsGroup = (props: ClipboardSettingsGroupProps) => {
    const { t, section, LabelWithHint, setIsRecording, setIsRecordingRich, setIsRecordingSequential } = props;
    const language = useSettingsStore(s => s.language);
    const [limitDraft, setLimitDraft] = useState(String(props.persistentLimit));

    useEffect(() => {
        setLimitDraft(String(props.persistentLimit));
    }, [props.persistentLimit, props.persistentLimitEnabled]);

    // A hidden recorder must not capture the next keystroke in a different settings page.
    useEffect(() => () => {
        setIsRecording(false);
        setIsRecordingRich(false);
        setIsRecordingSequential(false);
    }, [section, setIsRecording, setIsRecordingRich, setIsRecordingSequential]);

    const reportFailure = () => {
        const message = caption(["设置保存失败，请重试", "設定儲存失敗，請重試", "Could not save the setting. Please try again."], language);
        void emitTo("main", "toast", message).catch(console.error);
    };

    const commitLimit = () => {
        const value = parseInt(limitDraft, 10);
        if (!Number.isFinite(value)) {
            setLimitDraft(String(props.persistentLimit));
            return;
        }
        const limit = Math.max(50, Math.min(99999, value));
        setLimitDraft(String(limit));
        if (limit === props.persistentLimit) return;
        props.setPersistentLimit(limit);
        props.saveAppSetting("persistent_limit", String(limit));
    };

    const toggle = (key: string, checked: boolean, change: (value: boolean) => void) => (
        <div className="setting-item" data-setting={key}>
            <LabelWithHint hintKey={key} />
            <SettingSwitch hintKey={key} checked={checked} onChange={change} />
        </div>
    );

    // Only the settings without their own synchronization hook need an explicit save.
    const savedToggle = (key: string, checked: boolean, update?: (enabled: boolean) => void) =>
        toggle(key, checked, enabled => {
            update?.(enabled);
            props.saveAppSetting(key, String(enabled));
        });

    const shortcut = (
        key: "hotkey" | "sequential_hotkey" | "rich_paste_hotkey",
        keys: string[],
        recording: boolean,
        setRecording: (value: boolean) => void,
        update: (value: string) => void,
    ) => (
        <div className="setting-item column" data-setting={key}>
            <LabelWithHint hintKey={key} />
            <button
                type="button"
                className={`clipboard-shortcut${recording ? " recording" : ""}`}
                disabled={key === "hotkey" && props.registryWinVEnabled}
                {...settingLabels(key)}
                aria-pressed={recording}
                onClick={() => {
                    setIsRecording(false);
                    setIsRecordingSequential(false);
                    setIsRecordingRich(false);
                    if (!recording) setRecording(true);
                }}
                onKeyDown={e => {
                    if (!recording) return;
                    e.preventDefault();
                    e.stopPropagation();
                    if (e.key === "Escape") {
                        setRecording(false);
                        return;
                    }
                    if (key === "hotkey" && e.metaKey) return;
                    const pressed = e.key.toUpperCase();
                    if (["CONTROL", "SHIFT", "ALT", "META"].includes(pressed)) return;
                    const modifiers = [];
                    if (e.ctrlKey) modifiers.push("Ctrl");
                    if (e.shiftKey) modifiers.push("Shift");
                    if (e.altKey) modifiers.push("Alt");
                    update([...modifiers, pressed].join("+"));
                }}
            >
                {recording || keys.length === 0
                    ? <span className="shortcut-status">{t(recording ? "waiting_for_input" : "not_set")}</span>
                    : keys.map((part, i) => <kbd key={i}>{part}</kbd>)}
            </button>
            {recording && (
                <div className="clipboard-recording-help" role="status">
                    {t("hotkey_recording_esc")} · {t("win_key_not_recommended")}
                </div>
            )}
        </div>
    );

    const changePasteMethod = async (value: string) => {
        try {
            if (value === "game_mode" && !await invoke<boolean>("check_is_admin")) {
                const approved = await ask(t("game_mode_admin_required"), { title: t("admin_required"), kind: "warning" });
                if (!approved) return;
                // The elevated process reads the saved setting when it starts.
                await invoke("save_setting", { key: "app.paste_method", value });
                await invoke("restart_as_admin");
                return;
            }
            await invoke("save_setting", { key: "app.paste_method", value });
            props.setPasteMethod(value);
        } catch {
            reportFailure();
        }
    };

    const changeWinV = async (enabled: boolean) => {
        const previous = props.appSettings["app.pre_win_v_hotkey"];
        const restored = previous !== undefined && previous !== "Win+V" ? previous : "Alt+C";
        const target = enabled ? "Win+V" : restored;
        if (props.checkHotkeyConflict(target, "main")) return;
        setIsRecording(false);
        if (enabled && props.hotkey !== "Win+V") {
            if (!await props.saveAppSetting("pre_win_v_hotkey", props.hotkey)) return;
        }
        // The previous shortcut may now be in use by another application.
        if (!await props.updateHotkey(target)) return;
        if (await props.saveAppSetting("use_win_v_shortcut", String(enabled))) {
            props.setRegistryWinVEnabled(enabled);
        } else {
            await props.updateHotkey(props.hotkey);
        }
    };

    const privacyDetails = (
        key: string, open: boolean, setOpen: (value: boolean) => void, children: ReactNode
    ) => (
        <div className="setting-item column pref-disclosure" data-setting={key}>
            <button type="button" className="pref-section clipboard-privacy-header"
                aria-expanded={open} aria-controls={`setting-details-${key}`}
                {...settingLabels(key)} onClick={() => setOpen(!open)}>
                <LabelWithHint hintKey={key} />
                {open ? <ChevronDown size={15} aria-hidden /> : <ChevronRight size={15} aria-hidden />}
            </button>
            <div id={`setting-details-${key}`} hidden={!open}>{open && children}</div>
        </div>
    );

    if (section === "history") return (
        <>
            <h3 className="settings-subtitle">{caption(["历史保存", "儲存紀錄", "Retention"], language)}</h3>
            {toggle("persistent", props.persistent, props.setPersistent)}
            {props.persistent && savedToggle("persistent_limit_enabled", props.persistentLimitEnabled, props.setPersistentLimitEnabled)}
            {props.persistent && props.persistentLimitEnabled && (
                <div className="setting-item" data-setting="persistent_limit">
                    <LabelWithHint hintKey="persistent_limit" />
                    <input
                        type="number"
                        className="clipboard-history-limit"
                        min={50}
                        max={99999}
                        {...settingLabels("persistent_limit")}
                        value={limitDraft}
                        onFocus={e => {
                            e.currentTarget.select();
                            invoke("focus_clipboard_window").catch(console.error);
                        }}
                        onChange={e => {
                            const value = e.currentTarget.value;
                            if (/^\d*$/.test(value)) setLimitDraft(value);
                        }}
                        onBlur={commitLimit}
                        onKeyDown={e => {
                            if (e.key === "Enter") {
                                e.preventDefault();
                                e.currentTarget.blur();
                            }
                        }}
                    />
                </div>
            )}

            <h3 className="settings-subtitle">{caption(["记录内容", "記錄內容", "What to capture"], language)}</h3>
            {toggle("capture_files", props.captureFiles, props.setCaptureFiles)}
            {toggle("capture_rich_text", props.captureRichText, props.setCaptureRichText)}
            {savedToggle("rich_text_snapshot_preview", props.richTextSnapshotPreview, props.setRichTextSnapshotPreview)}

            <h3 className="settings-subtitle">{caption(["复制时自动处理", "複製時自動處理", "On copy"], language)}</h3>
            {toggle("deduplicate", props.deduplicate, props.setDeduplicate)}
            {savedToggle("clean_link_tracking", props.appSettings["app.clean_link_tracking"] !== "false")}
            {savedToggle("merge_pdf_lines", props.appSettings["app.merge_pdf_lines"] !== "false")}

            <h3 className="settings-subtitle">{caption(["列表显示", "清單顯示", "List display"], language)}</h3>
            {savedToggle("auto_hide_tags", props.autoHideTags, props.setAutoHideTags)}
            {savedToggle("pinned_collapsed", props.pinnedCollapsed, props.setPinnedCollapsed)}
        </>
    );

    if (section === "paste") return (
        <>
            <div className="setting-item column" data-setting="paste_method">
                <LabelWithHint hintKey="paste_method" />
                <SettingsSelect
                    value={props.pasteMethod}
                    placeholder={t("paste_method")}
                    options={["shift_insert", "ctrl_v", "game_mode"].map(value => ({
                        value, label: t(`paste_method_${value}`)
                    }))}
                    onChange={changePasteMethod}
                />
            </div>

            <h3 className="settings-subtitle">{caption(["粘贴后", "貼上後", "After pasting"], language)}</h3>
            {savedToggle("delete_after_paste", props.deleteAfterPaste, props.setDeleteAfterPaste)}
            {savedToggle("move_to_top_after_paste", props.moveToTopAfterPaste, props.setMoveToTopAfterPaste)}

            <h3 className="settings-subtitle">{caption(["快捷粘贴", "快速貼上", "Paste shortcuts"], language)}</h3>
            {savedToggle("quick_paste_enabled", props.quickPasteEnabled, props.setQuickPasteEnabled)}
            {toggle("sequential_mode", props.sequentialMode, props.setSequentialModeState)}
            {shortcut("sequential_hotkey", props.sequentialHotkey.split("+").filter(Boolean),
                props.isRecordingSequential, setIsRecordingSequential, props.updateSequentialHotkey)}
            {shortcut("rich_paste_hotkey", props.richPasteHotkey.split("+").filter(Boolean),
                props.isRecordingRich, setIsRecordingRich, props.updateRichPasteHotkey)}
        </>
    );

    if (section === "shortcuts") return (
        <>
            {shortcut("hotkey", props.hotkeyParts, props.isRecording, setIsRecording, props.updateHotkey)}
            {toggle("use_win_v_shortcut", props.registryWinVEnabled, changeWinV)}
            {savedToggle("disable_hotkeys_fullscreen", props.appSettings["app.disable_hotkeys_fullscreen"] === "true")}
        </>
    );

    return (
        <>
            {toggle("privacy_protection", props.privacyProtection, enabled => {
                invoke("set_privacy_protection", { enabled })
                    .then(() => props.setPrivacyProtection(enabled)).catch(reportFailure);
            })}
            {privacyDetails("privacy_protection_kinds", props.privacyKindsOpen, props.setPrivacyKindsOpen,
                <div className="clipboard-privacy-kinds" role="group" {...settingLabels("privacy_protection_kinds")}>
                    {["phone", "idcard", "email", "secret", "password"].map(kind => (
                        <label key={kind}>
                            <input
                                type="checkbox"
                                checked={props.privacyProtectionKinds.includes(kind)}
                                onChange={e => {
                                    const kinds = e.currentTarget.checked
                                        ? [...props.privacyProtectionKinds, kind]
                                        : props.privacyProtectionKinds.filter(value => value !== kind);
                                    props.setPrivacyProtectionKinds(kinds);
                                    invoke("set_privacy_protection_kinds", { kinds }).catch(() => {
                                        props.setPrivacyProtectionKinds(props.privacyProtectionKinds);
                                        reportFailure();
                                    });
                                }}
                            />
                            {t(`privacy_kind_${kind}`)}
                        </label>
                    ))}
                </div>
            )}
            {privacyDetails("privacy_protection_custom_rules", props.privacyRulesOpen, props.setPrivacyRulesOpen,
                <textarea
                    className="clipboard-privacy-rules"
                    rows={4}
                    {...settingLabels("privacy_protection_custom_rules")}
                    placeholder={t("privacy_protection_custom_rules_placeholder")}
                    value={props.privacyProtectionCustomRules}
                    onFocus={() => invoke("focus_clipboard_window").catch(console.error)}
                    onChange={e => {
                        const rules = e.currentTarget.value;
                        props.setPrivacyProtectionCustomRules(rules);
                        invoke("set_privacy_protection_custom_rules", { rules }).catch(reportFailure);
                    }}
                />
            )}
        </>
    );
};

export default ClipboardSettingsGroup;
