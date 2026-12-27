import { useLayoutEffect, useRef } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { invoke } from "@tauri-apps/api/core";
import { FolderOpen, X } from "lucide-react";
import AppSelector from "./AppSelector";
import type { InstalledAppOption } from "../../app/types";
import "./AppSelector.css";

interface AppSelectorModalProps {
    show: string | null;
    installedApps: InstalledAppOption[];
    current: string;
    systemApp?: string;
    kind: string;
    t: (key: string) => string;
    onClose: () => void;
    onSave: (type: string, val: string) => void;
}

export default function AppSelectorModal({ show, installedApps, current, systemApp, kind, t, onClose, onSave }: AppSelectorModalProps) {
    const ref = useRef<HTMLDialogElement>(null);

    useLayoutEffect(() => {
        const dialog = ref.current;
        if (!show || !dialog) return;
        dialog.showModal();
        dialog.querySelector("input")?.focus();
        void invoke("focus_clipboard_window").catch(console.error);
        // Let WebView2 handle Enter for the search box and the footer buttons.
        void invoke("set_search_focused", { focused: true }).catch(console.error);
        return () => {
            dialog.close();
            void invoke("set_search_focused", { focused: false }).catch(console.error);
        };
    }, [show]);

    if (!show) return null;
    const choose = (value: string) => {
        if (value !== current) onSave(show, value);
        onClose();
    };
    const browse = async () => {
        const dialog = ref.current;
        try {
            const selected = await open({
                multiple: false,
                filters: [{ name: t("select_app_title"), extensions: ["exe", "cmd", "bat", "lnk"] }]
            });
            if (selected && dialog?.open) choose(selected);
        } catch (err) { console.error(err); }
    };

    return <dialog ref={ref} className="app-picker" aria-labelledby="app-picker-heading"
        aria-describedby="app-picker-kind" onCancel={e => { e.preventDefault(); onClose(); }}
        onClick={e => {
            if (e.target !== e.currentTarget) return;
            const box = e.currentTarget.getBoundingClientRect();
            if (e.clientX < box.left || e.clientX > box.right || e.clientY < box.top || e.clientY > box.bottom) onClose();
        }}>
        <div className="app-picker-header">
            <div>
                <h3 id="app-picker-heading">{t("select_app_title")}</h3>
                <p id="app-picker-kind">{t("app_picker_kind").replace("{kind}", kind)}</p>
            </div>
            <button type="button" className="app-picker-close" aria-label={t("close")} onClick={onClose}><X size={17} /></button>
        </div>
        <AppSelector key={show} type={show} installedApps={installedApps} current={current}
            systemApp={systemApp} onSelect={choose} t={t} />
        <footer>
            <button type="button" className="app-picker-browse" onClick={browse}>
                <FolderOpen size={15} />{t("browse_file")}
            </button>
            <button type="button" className="app-picker-cancel" onClick={onClose}>{t("cancel")}</button>
        </footer>
    </dialog>;
}
