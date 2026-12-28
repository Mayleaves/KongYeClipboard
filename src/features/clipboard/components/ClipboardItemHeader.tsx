import type { ReactNode } from "react";
import { Code, File, FileText, Image, Link, LockKeyhole, Pin, Type, Video } from "lucide-react";
import { translations } from "../../../locales";
import { getConciseTime } from "../../../shared/lib/utils";
import { useSettingsStore } from "../../../shared/store/settingsStore";
import type { Locale } from "../../../shared/types";
import "./ClipboardItemHeader.css";

const badges = {
    text: [Type, "badge_text"],
    image: [Image, "type_image"],
    url: [Link, "badge_link"],
    rich_text: [FileText, "type_rich_text"],
    code: [Code, "type_code"],
    file: [File, "type_file"],
    video: [Video, "type_video"],
    masked: [LockKeyhole, "badge_hidden"]
} as const;

type HeaderProps = {
    sourceApp?: string;
    sourceAppIcon?: string | null;
    showTypeBadge?: boolean;
    contentType: string;
    masked?: boolean;
    timestamp?: number;
    language?: Locale;
    pinned?: boolean;
    children?: ReactNode;
};

export default function ClipboardItemHeader({
    sourceApp, sourceAppIcon, showTypeBadge = true, contentType, masked, timestamp, language, pinned, children
}: HeaderProps) {
    const locale = language ?? useSettingsStore.getState().language;
    const type = contentType === "link" ? "url" : contentType;
    const kind = masked ? "masked" : Object.prototype.hasOwnProperty.call(badges, type)
        ? type as keyof typeof badges : "text";
    const [Icon, label] = badges[kind];
    const badge = showTypeBadge && (
        <span className="item-type-badge" data-type={kind}>
            <Icon size={11} aria-hidden />
            {translations[locale][label]}
        </span>
    );
    return (
        <div className="item-header">
            <div className="item-app-info">
                {children}
                {pinned && <Pin size={10} style={{ color: "var(--accent-color)", marginRight: -2, flexShrink: 0 }} />}
                {sourceAppIcon
                    ? <img src={sourceAppIcon} className="source-app-icon" alt="" />
                    : badge || <Icon size={14} aria-hidden />}
                {sourceApp && <span className="item-app-name">{sourceApp}</span>}
                {sourceAppIcon && badge}
            </div>
            <div className="item-timestamp">
                {timestamp != null && language ? getConciseTime(timestamp, language) : null}
            </div>
        </div>
    );
}
