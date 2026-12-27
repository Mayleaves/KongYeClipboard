import type { ComponentType, CSSProperties } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ask } from "@tauri-apps/plugin-dialog";
import { useSettingsStore } from "../../../../shared/store/settingsStore";

interface LabelWithHintProps {
    hintKey: string;
}

interface GeneralSettingsGroupProps {
    t: (key: string) => string;
    LabelWithHint: ComponentType<LabelWithHintProps>;
    autoStart: boolean;
    setAutoStart: (val: boolean) => void;
    autoStartAdmin: boolean;
    setAutoStartAdmin: (val: boolean) => void;
    silentStart: boolean;
    setSilentStart: (val: boolean) => void;
    hideTrayIcon: boolean;
    setHideTrayIcon: (val: boolean) => void;
    edgeDocking: boolean;
    setEdgeDocking: (val: boolean) => void;
    followMouse: boolean;
    setFollowMouse: (val: boolean) => void;
    followCaret: boolean;
    setFollowCaret: (val: boolean) => void;
    soundEnabled: boolean;
    setSoundEnabled: (val: boolean) => void;
    soundVolume: number;
    setSoundVolume: (val: number) => void;
    pasteSoundEnabled: boolean;
    setPasteSoundEnabled: (val: boolean) => void;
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
    saveAppSetting: (key: string, val: string) => void;
}

interface SwitchProps {
    hintKey: string;
    checked: boolean;
    disabled?: boolean;
    onChange: (enabled: boolean) => void;
}

export function SettingSwitch({ hintKey, checked, disabled, onChange }: SwitchProps) {
    return (
        <label className="switch">
            <input className="cb" type="checkbox" checked={checked} disabled={disabled}
                aria-labelledby={`setting-title-${hintKey}`} aria-describedby={`setting-help-${hintKey}`}
                onChange={event => onChange(event.currentTarget.checked)} />
            <span className="toggle slider" aria-hidden="true" />
        </label>
    );
}

interface RangeProps {
    hintKey: string;
    LabelWithHint: ComponentType<LabelWithHintProps>;
    value: number;
    min: number;
    max: number;
    unit: string;
    disabled?: boolean;
    onChange: (value: number) => void;
}

export function SettingRange({ hintKey, LabelWithHint, value, min, max, unit, disabled, onChange }: RangeProps) {
    const progress = Math.max(0, Math.min(100, (value - min) * 100 / (max - min)));
    return (
        <div className="setting-item column" data-setting={hintKey}>
            <div className="settings-range-label">
                <LabelWithHint hintKey={hintKey} />
                <output htmlFor={`range-${hintKey}`}>{value}{unit}</output>
            </div>
            <input id={`range-${hintKey}`} type="range" min={min} max={max} step={1}
                value={value} disabled={disabled} aria-valuetext={`${value}${unit}`}
                aria-labelledby={`setting-title-${hintKey}`} aria-describedby={`setting-help-${hintKey}`}
                style={{ "--range-progress": `${progress}%` } as CSSProperties}
                onChange={event => onChange(event.currentTarget.valueAsNumber)} />
        </div>
    );
}

const subtitles = {
    zh: ["启动与权限", "窗口与工具", "提示音"],
    tw: ["啟動與權限", "視窗與工具", "提示音"],
    en: ["Startup and permissions", "Window and tools", "Sounds"]
};

const GeneralSettingsGroup = ({
    t, LabelWithHint,
    autoStart, setAutoStart, autoStartAdmin, setAutoStartAdmin,
    silentStart, setSilentStart, hideTrayIcon, setHideTrayIcon,
    edgeDocking, setEdgeDocking, followMouse, setFollowMouse, followCaret, setFollowCaret,
    soundEnabled, setSoundEnabled, soundVolume, setSoundVolume, pasteSoundEnabled, setPasteSoundEnabled,
    scrollTopButtonEnabled, setScrollTopButtonEnabled, tagManagerEnabled, setTagManagerEnabled,
    stickyEnabled, onToggleSticky, saveAppSetting
}: GeneralSettingsGroupProps) => {
    const language = useSettingsStore(state => state.language);
    const [startup, windowTools, sounds] = subtitles[language];
    const reportError = (error: unknown) => alert(`${t('error')}\n${error}`);

    const applySwitch = async (command: string, enabled: boolean, set: (value: boolean) => void) => {
        try {
            await invoke(command, command === "set_tray_visible" ? { visible: !enabled } : { enabled });
            set(enabled);
        } catch (error) {
            reportError(error);
        }
    };

    const changeAdminStartup = async (enabled: boolean) => {
        // The restart must await persistence. Undo the request if UAC is cancelled.
        const saveIntent = (value: boolean) => invoke("save_setting", {
            key: "app.autostart_admin", value: String(value)
        });
        try {
            if (!await invoke<boolean>("check_is_admin")) {
                const confirmed = await ask(
                    t(enabled ? "autostart_admin_requires_admin" : "autostart_admin_disable_requires_admin"),
                    { title: t("autostart_admin"), kind: "warning" }
                );
                if (!confirmed) return;
                await saveIntent(enabled);
                try {
                    await invoke("restart_as_admin");
                } catch (error) {
                    await saveIntent(autoStartAdmin);
                    throw error;
                }
                return;
            }
            await invoke("set_autostart_admin", { enabled });
            setAutoStartAdmin(enabled);
            if (enabled) setAutoStart(false);
            await saveIntent(enabled);
        } catch (error) {
            alert(`${t('autostart_admin_failed')}\n${error}`);
        }
    };

    const position = followCaret ? "follow_caret" : followMouse ? "follow_mouse" : "center_screen";
    const changePosition = async (next: string) => {
        const caret = next === "follow_caret";
        const mouse = next === "follow_mouse";
        const results = await Promise.allSettled([
            invoke("set_follow_caret", { enabled: caret }),
            invoke("set_follow_mouse", { enabled: mouse })
        ]);
        const failure = results.find(result => result.status === "rejected");
        if (failure?.status === "rejected") {
            await Promise.allSettled([
                invoke("set_follow_caret", { enabled: followCaret }),
                invoke("set_follow_mouse", { enabled: followMouse })
            ]);
            reportError(failure.reason);
            return;
        }
        setFollowCaret(caret);
        setFollowMouse(mouse);
    };

    return (
        <>
            <h3 className="settings-subtitle">{startup}</h3>
            <div className="setting-item" data-setting="autostart">
                <LabelWithHint hintKey="autostart" />
                <SettingSwitch hintKey="autostart" checked={autoStart && !autoStartAdmin} disabled={autoStartAdmin}
                    onChange={enabled => applySwitch("toggle_autostart", enabled, setAutoStart)} />
            </div>
            <div className="setting-item" data-setting="autostart_admin">
                <LabelWithHint hintKey="autostart_admin" />
                <SettingSwitch hintKey="autostart_admin" checked={autoStartAdmin} onChange={changeAdminStartup} />
            </div>
            <div className="setting-item" data-setting="silent_start">
                <LabelWithHint hintKey="silent_start" />
                <SettingSwitch hintKey="silent_start" checked={silentStart}
                    onChange={enabled => applySwitch("set_silent_start", enabled, setSilentStart)} />
            </div>
            <div className="setting-item" data-setting="hide_tray_icon">
                <LabelWithHint hintKey="hide_tray_icon" />
                <SettingSwitch hintKey="hide_tray_icon" checked={hideTrayIcon}
                    onChange={enabled => applySwitch("set_tray_visible", enabled, setHideTrayIcon)} />
            </div>
            <div className="setting-item" data-setting="restart_as_admin">
                <LabelWithHint hintKey="restart_as_admin" />
                <button type="button" className="btn-icon" aria-describedby="setting-help-restart_as_admin"
                    onClick={() => invoke("restart_as_admin").catch(reportError)}>
                    {t("restart")}
                </button>
            </div>

            <h3 className="settings-subtitle">{windowTools}</h3>
            <div className="setting-item" data-setting="edge_docking">
                <LabelWithHint hintKey="edge_docking" />
                <SettingSwitch hintKey="edge_docking" checked={edgeDocking}
                    onChange={enabled => applySwitch("set_edge_docking", enabled, setEdgeDocking)} />
            </div>
            <div className="setting-item column" data-setting="popup_position">
                <LabelWithHint hintKey="popup_position" />
                <div className="settings-choices" role="group" aria-labelledby="setting-title-popup_position"
                    aria-describedby="setting-help-popup_position">
                    {["follow_caret", "follow_mouse", "center_screen"].map(key => (
                        <button type="button" key={key} aria-pressed={position === key}
                            className={`btn-icon${position === key ? " active" : ""}`}
                            onClick={() => changePosition(key)}>
                            {t(key)}
                        </button>
                    ))}
                </div>
            </div>
            <div className="setting-item" data-setting="show_scroll_top_button">
                <LabelWithHint hintKey="show_scroll_top_button" />
                <SettingSwitch hintKey="show_scroll_top_button" checked={scrollTopButtonEnabled}
                    onChange={enabled => {
                        setScrollTopButtonEnabled(enabled);
                        saveAppSetting("show_scroll_top_button", String(enabled));
                    }} />
            </div>
            <div className="setting-item" data-setting="tag_manager_enabled">
                <LabelWithHint hintKey="tag_manager_enabled" />
                <SettingSwitch hintKey="tag_manager_enabled" checked={tagManagerEnabled}
                    onChange={enabled => {
                        setTagManagerEnabled(enabled);
                        saveAppSetting("tag_manager_enabled", String(enabled));
                    }} />
            </div>
            <div className="setting-item" data-setting="sticky_enabled">
                <LabelWithHint hintKey="sticky_enabled" />
                <SettingSwitch hintKey="sticky_enabled" checked={stickyEnabled} onChange={onToggleSticky} />
            </div>

            <h3 className="settings-subtitle">{sounds}</h3>
            <div className="setting-item" data-setting="sound_enabled">
                <LabelWithHint hintKey="sound_enabled" />
                <SettingSwitch hintKey="sound_enabled" checked={soundEnabled}
                    onChange={enabled => applySwitch("set_sound_enabled", enabled, setSoundEnabled)} />
            </div>
            <SettingRange hintKey="sound_volume" LabelWithHint={LabelWithHint} value={soundVolume}
                min={0} max={100} unit="%" disabled={!soundEnabled} onChange={setSoundVolume} />
            <div className="setting-item" data-setting="sound_paste_enabled">
                <LabelWithHint hintKey="sound_paste_enabled" />
                <SettingSwitch hintKey="sound_paste_enabled" checked={pasteSoundEnabled} disabled={!soundEnabled}
                    onChange={enabled => {
                        setPasteSoundEnabled(enabled);
                        saveAppSetting("sound_paste_enabled", String(enabled));
                    }} />
            </div>
        </>
    );
};

export default GeneralSettingsGroup;
