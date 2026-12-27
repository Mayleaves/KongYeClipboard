import { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { AppWindow, Check, Monitor, Search, SearchX, X } from "lucide-react";
import { getSourceAppIcon, peekSourceAppIcon } from "../../../shared/lib/sourceAppIcon";
import type { InstalledAppOption } from "../../app/types";

const associations: Record<string, [string, RegExp]> = {
    image: [".png", /photo|paint|image|adobe|picture|snip|viewer|画图|照片|看图/i],
    text: [".txt", /text|note|code|edit|write|office|word|记事本|文档/i],
    code: [".txt", /text|note|code|edit|write|office|word|记事本|文档/i],
    url: [".html", /browser|chrome|edge|firefox|web|internet/i],
    video: [".mp4", /player|video|vlc|视频|影音/i]
};
const pathKey = (value: string) => value.trim().replace(/\//g, "\\").toLowerCase();
const appName = (path: string) => path.split(/[\\/]/).pop()?.replace(/\.exe$/i, "") || path;

function AppIcon({ path }: { path: string }) {
    const ref = useRef<HTMLSpanElement>(null);
    const [icon, setIcon] = useState(() => peekSourceAppIcon(path));
    useEffect(() => {
        if (!path || icon !== undefined || !ref.current) return;
        let live = true;
        const observer = new IntersectionObserver(([entry]) => {
            if (!entry.isIntersecting) return;
            observer.disconnect();
            void getSourceAppIcon(path).then(value => { if (live) setIcon(value); });
        });
        observer.observe(ref.current);
        return () => { live = false; observer.disconnect(); };
    }, [path, icon]);
    return <span className="app-picker-icon" ref={ref}>
        {!path ? <Monitor size={18} /> : icon ? <img src={icon} alt="" /> : <AppWindow size={17} />}
    </span>;
}

interface Props {
    type: string;
    installedApps: InstalledAppOption[];
    current: string;
    systemApp?: string;
    onSelect: (value: string) => void;
    t: (key: string) => string;
}

export default function AppSelector({ type, installedApps, current, systemApp, onSelect, t }: Props) {
    const [associated, setAssociated] = useState<InstalledAppOption[]>();
    const [query, setQuery] = useState("");
    const [active, setActive] = useState(-1);
    const input = useRef<HTMLInputElement>(null);
    const list = useRef<HTMLDivElement>(null);
    const [extension, suggested] = associations[type];
    useEffect(() => {
        let live = true;
        void invoke<{ name: string; path: string }[]>("get_associated_apps", { extension })
            .then(rows => { if (live) setAssociated(rows.map(app => ({ label: app.name, value: app.path }))); })
            .catch(() => { if (live) setAssociated([]); });
        return () => { live = false; };
    }, [extension]);

    const choices = useMemo(() => {
        const seen = new Set<string>();
        const rows: (InstalledAppOption & { group: string })[] = [];
        const add = (app: InstalledAppOption, group: string) => {
            const key = pathKey(app.value);
            if (!key || seen.has(key)) return;
            seen.add(key);
            rows.push({ ...app, label: appName(app.label || app.value), group });
        };
        rows.push({ label: t("pref_default"), value: "", group: "" });
        for (const app of associated ?? []) add(app, "system_recommended");
        for (const app of installedApps) {
            if (suggested.test(app.label)) add(app, "system_recommended");
        }
        for (const app of installedApps) add(app, "all_apps");
        if (current) add({ label: appName(current), value: current }, "all_apps");
        return rows;
    }, [associated, installedApps, current, suggested, t]);
    const search = pathKey(query);
    const matches = search ? choices.filter(app =>
        app.label.toLowerCase().includes(search) || pathKey(app.value).includes(search)) : choices;
    const index = active >= matches.length ? -1 : active;
    const move = (step: number) => {
        if (!matches.length) return;
        setActive(previous => previous < 0 ? (step > 0 ? 0 : matches.length - 1)
            : Math.max(0, Math.min(matches.length - 1, previous + step)));
    };
    const moveRef = useRef(move);
    moveRef.current = move;
    useEffect(() => {
        // When the native panel owns the arrows, WebView2 receives navigation events instead.
        const off = listen<string>("navigation-action", ({ payload }) => {
            if (document.activeElement !== input.current) return;
            if (payload === "up" || payload === "down") moveRef.current(payload === "up" ? -1 : 1);
        });
        return () => { void off.then(remove => remove()); };
    }, []);
    useEffect(() => {
        if (index === -1) list.current?.scrollTo(0, 0);
        else list.current?.querySelector(".is-active")?.scrollIntoView({ block: "nearest" });
    }, [index, search]);
    const filter = (value: string) => {
        setQuery(value);
        setActive(-1);
        list.current?.scrollTo(0, 0);
    };

    return <>
        <div className="app-picker-search">
            <Search size={15} />
            <input ref={input} role="combobox" aria-expanded="true" aria-controls="app-picker-options"
                aria-activedescendant={index < 0 ? undefined : "app-option-" + index}
                aria-label={t("search_apps_placeholder")} placeholder={t("search_apps_placeholder")}
                value={query} onChange={e => filter(e.target.value)}
                onKeyDown={e => {
                    if (e.nativeEvent.isComposing || e.keyCode === 229) return;
                    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
                        e.preventDefault();
                        move(e.key === "ArrowDown" ? 1 : -1);
                    } else if (e.key === "Enter" && !e.repeat) {
                        e.preventDefault();
                        const row = matches[index < 0 && search ? 0 : index];
                        if (row) onSelect(row.value);
                    }
                }} />
            {query && <button type="button" aria-label={t("pref_clear")} onClick={() => {
                filter(""); input.current?.focus();
            }}><X size={14} /></button>}
        </div>
        <div ref={list} className="app-picker-list" id="app-picker-options" role="listbox" aria-label={t("select_app_title")}>
            {matches.map(({ label, value, group }, i) => {
                const selected = pathKey(value) === pathKey(current);
                return <div key={pathKey(value)} role="presentation">
                    {group && matches[i - 1]?.group !== group && <div className="app-picker-group">{t(group)}</div>}
                    <button type="button" role="option" tabIndex={-1} id={"app-option-" + i} aria-selected={selected}
                        title={value || systemApp || label} className={index === i ? "is-active" : ""}
                        onClick={() => onSelect(value)}>
                        <AppIcon path={value} />
                        <span className="app-picker-name">{label}</span>
                        {selected && <Check size={16} strokeWidth={2.4} />}
                    </button>
                </div>;
            })}
            {!matches.length && <div className="app-picker-empty" role="status">
                <SearchX size={23} />{t(associated ? "app_picker_empty" : "searching_apps")}
            </div>}
        </div>
    </>;
}
