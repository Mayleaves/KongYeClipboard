import { open, ask, message } from "@tauri-apps/plugin-dialog";
import { invoke } from "@tauri-apps/api/core";
import { FolderOpen, FolderInput, RotateCcw } from "lucide-react";
import type { ComponentType } from "react";
import type { SettingsPanelProps } from "../SettingsPanel";

type Props = Pick<SettingsPanelProps, "t" | "dataPath" | "handleResetSettings"> & {
    LabelWithHint: ComponentType<{hintKey: string}>;
};

export default function DataSettingsGroup({t, dataPath, handleResetSettings, LabelWithHint}: Props) {
    async function changeLocation() {
        try {
            const newPath = await open({ directory: true, multiple: false, title: t("change_data_path") });
            if (!newPath || newPath.toLowerCase() === dataPath.toLowerCase()) return;
            const confirmed = await ask(dataPath + " → " + newPath + "\n\n" + t("data_move_confirm").replace("{path}", newPath), {
                title: t("change_data_path"), kind: "warning", okLabel: t("confirm"), cancelLabel: t("cancel")
            });
            if (!confirmed) return;
            await invoke("set_data_path", { newPath });
            await message(t("data_move_success"), {title: t("notice"), kind: "info"});
            await invoke("relaunch");
        } catch (error) {
            await message(t("data_move_failed").replace("{e}", String(error)), {title: t("error"), kind: "error"});
        }
    }

    return <>
        <div className="setting-item column" data-setting="data_path">
            <LabelWithHint hintKey="data_path" />
            <code className="pref-path">{dataPath}</code>
            <div className="settings-choices">
                <button className="btn-icon" onClick={() => invoke("open_data_folder").catch(console.error)}>
                    <FolderOpen size={15} />{t("open_folder")}
                </button>
                <button className="btn-icon" onClick={changeLocation}><FolderInput size={15} />{t("change_data_path")}</button>
            </div>
        </div>
        <div className="setting-item column" data-setting="reset">
            <LabelWithHint hintKey="reset" />
            <button className="btn-icon pref-reset" onClick={handleResetSettings}>
                <RotateCcw size={14} />{t("reset_defaults")}
            </button>
        </div>
    </>;
}
