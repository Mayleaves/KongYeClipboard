import type { ComponentType, CSSProperties } from "react";
import type { Locale } from "../../../../shared/types";
import { getTagColor } from "../../../../shared/lib/utils";
import ClipboardItemHeader from "../../../clipboard/components/ClipboardItemHeader";
import { caption } from "../settingsCatalog";
import { SettingRange, SettingSwitch } from "./GeneralSettingsGroup";

interface AppearanceSettingsGroupProps {
    t: (key: string) => string;
    LabelWithHint: ComponentType<{ hintKey: string }>;
    language: Locale;
    setLanguage: (val: Locale) => void;
    windowShadowEnabled: boolean;
    setWindowShadowEnabled: (val: boolean) => void;
    colorMode: 'dark' | 'light' | 'system';
    setColorMode: (val: 'dark' | 'light' | 'system') => void;
    showSourceAppIcon: boolean;
    setShowSourceAppIcon: (val: boolean) => void;
    showTypeBadge: boolean;
    setShowTypeBadge: (val: boolean) => void;
    vibrancyEnabled: boolean;
    setVibrancyEnabled: (val: boolean) => void;
    compactMode: boolean;
    setCompactMode: (val: boolean) => void;
    clipboardItemFontSize: number;
    setClipboardItemFontSize: (val: number) => void;
    clipboardTagFontSize: number;
    setClipboardTagFontSize: (val: number) => void;
    saveAppSetting: (key: string, val: string) => void;
}

// A made-up notes app. The example never requests a real entry or an app icon.
const notesIcon = "data:image/svg+xml," + encodeURIComponent(
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect width="16" height="16" rx="3" fill="#1472cb"/><path stroke="white" stroke-width="1.5" d="M3 5h10M3 8h10M3 11h6"/></svg>'
);

const AppearanceSettingsGroup = ({
    t, LabelWithHint, language, setLanguage, windowShadowEnabled, setWindowShadowEnabled,
    colorMode, setColorMode, showSourceAppIcon, setShowSourceAppIcon,
    showTypeBadge, setShowTypeBadge,
    vibrancyEnabled, setVibrancyEnabled, compactMode, setCompactMode,
    clipboardItemFontSize, setClipboardItemFontSize, clipboardTagFontSize, setClipboardTagFontSize,
    saveAppSetting
}: AppearanceSettingsGroupProps) => {
    const tag = caption(["日程", "行程", "Plans"], language);

    return (
        <>
            <h3 className="settings-subtitle">
                {caption(["语言与窗口", "語言與視窗", "Language and window"], language)}
            </h3>
            <div className="setting-item column" data-setting="color_mode">
                <LabelWithHint hintKey="color_mode" />
                <div className="settings-choices" role="group" aria-labelledby="setting-title-color_mode"
                    aria-describedby="setting-help-color_mode">
                    {(["light", "dark", "system"] as const).map(mode => (
                        <button type="button" key={mode} aria-pressed={colorMode === mode}
                            className={`btn-icon${colorMode === mode ? " active" : ""}`}
                            onClick={() => {
                                setColorMode(mode);
                            }}>
                            {t(`${mode}_mode`)}
                        </button>
                    ))}
                </div>
            </div>
            <div className="setting-item column" data-setting="language">
                <LabelWithHint hintKey="language" />
                <div className="settings-choices" role="group" aria-labelledby="setting-title-language"
                    aria-describedby="setting-help-language">
                    {([["zh", "简体中文"], ["tw", "繁體中文"], ["en", "English"]] as const).map(([value, name]) => (
                        <button type="button" key={value} aria-pressed={language === value}
                            className={`btn-icon${language === value ? " active" : ""}`}
                            onClick={() => {
                                setLanguage(value);
                                saveAppSetting("language", value);
                            }}>
                            {name}
                        </button>
                    ))}
                </div>
            </div>
            <div className="setting-item" data-setting="vibrancy_enabled">
                <LabelWithHint hintKey="vibrancy_enabled" />
                <SettingSwitch hintKey="vibrancy_enabled" checked={vibrancyEnabled}
                    onChange={enabled => {
                        setVibrancyEnabled(enabled);
                    }} />
            </div>
            <div className="setting-item" data-setting="window_shadow_enabled">
                <LabelWithHint hintKey="window_shadow_enabled" />
                <SettingSwitch hintKey="window_shadow_enabled" checked={windowShadowEnabled}
                    onChange={enabled => {
                        setWindowShadowEnabled(enabled);
                        saveAppSetting("window_shadow_enabled", String(enabled));
                    }} />
            </div>

            <h3 className="settings-subtitle">
                {caption(["列表效果预览", "清單效果預覽", "List preview"], language)}
            </h3>
            <div className={`history-item settings-card-preview${compactMode ? " compact" : ""}`}
                style={{
                    "--clipboard-item-font-size": `${clipboardItemFontSize}px`,
                    "--clipboard-tag-font-size": `${clipboardTagFontSize}px`,
                    height: "auto", pointerEvents: "none"
                } as CSSProperties}>
                <ClipboardItemHeader sourceApp="Notes.exe" contentType="text" language={language}
                    showTypeBadge={showTypeBadge}
                    sourceAppIcon={showSourceAppIcon ? notesIcon : null} />
                <div className="content-preview">
                    {caption(["周六三点图书馆见。", "週六三點圖書館見。", "See you at 3 pm."], language)}
                </div>
                <div className="item-footer">
                    <div className="item-tags-container">
                        <span className="tag-chip" style={{ background: getTagColor(tag) }}>{tag}</span>
                    </div>
                </div>
            </div>
            <div className="setting-item" data-setting="show_source_app_icon">
                <LabelWithHint hintKey="show_source_app_icon" />
                <SettingSwitch hintKey="show_source_app_icon" checked={showSourceAppIcon}
                    onChange={enabled => {
                        setShowSourceAppIcon(enabled);
                        saveAppSetting("show_source_app_icon", String(enabled));
                    }} />
            </div>
            <div className="setting-item" data-setting="show_type_badge">
                <LabelWithHint hintKey="show_type_badge" />
                <SettingSwitch hintKey="show_type_badge" checked={showTypeBadge}
                    onChange={enabled => {
                        setShowTypeBadge(enabled);
                        saveAppSetting("show_type_badge", String(enabled));
                    }} />
            </div>
            <div className="setting-item" data-setting="compact_mode">
                <LabelWithHint hintKey="compact_mode" />
                <SettingSwitch hintKey="compact_mode" checked={compactMode}
                    onChange={enabled => {
                        setCompactMode(enabled);
                        saveAppSetting("compact_mode", String(enabled));
                    }} />
            </div>
            <SettingRange hintKey="clipboard_item_font_size" LabelWithHint={LabelWithHint}
                value={clipboardItemFontSize} min={11} max={18} unit="px"
                onChange={size => {
                    setClipboardItemFontSize(size);
                    saveAppSetting("clipboard_item_font_size", String(size));
                }} />
            <SettingRange hintKey="clipboard_tag_font_size" LabelWithHint={LabelWithHint}
                value={clipboardTagFontSize} min={8} max={14} unit="px"
                onChange={size => {
                    setClipboardTagFontSize(size);
                    saveAppSetting("clipboard_tag_font_size", String(size));
                }} />
        </>
    );
};

export default AppearanceSettingsGroup;
