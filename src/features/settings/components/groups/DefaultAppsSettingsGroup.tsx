import { ChevronRight, Code2, FileText, Image, Link2, Video } from "lucide-react";
import type { SettingsPanelProps } from "../SettingsPanel";
import { appOptions, caption } from "../settingsCatalog";
import { valueLabel } from "../settingValues";

const icons = [FileText, Image, Video, Code2, Link2];

export default function DefaultAppsSettingsGroup(props: SettingsPanelProps & {
    changes: Map<string, {before: string; after: string}>;
}) {
    const { t, language, defaultApps, appSettings, setShowAppSelector, changes } = props;
    return <>
        <p className="pref-caption">{t("pref_apps_desc")}</p>
        <div className="pref-list">
            {appOptions.map(({ key, label }, index) => {
                const path = appSettings["app." + key];
                const defaultApp = defaultApps[key]?.split(/[/\\]/).pop()?.replace(/\.exe$/i, "");
                const name = valueLabel(props, key, path || "");
                const change = changes.get(key);
                const Icon = icons[index];
                return <button className="pref-row" data-setting={key} key={key} onClick={() => setShowAppSelector(key)}>
                    <Icon size={16} />
                    <span className="pref-label">
                        <strong>{caption(label, language)}</strong>
                        {change ? <span className="pref-comparison">{change.before && change.before + " → "}<strong>{change.after}</strong></span>
                          : <small>{!path && defaultApp ? name + " · " + defaultApp : name}</small>}
                    </span>
                    <ChevronRight size={15} />
                </button>;
            })}
        </div>
    </>;
}
