import type { ReactNode } from "react";
import { Code, File, FileText, Image, Link, Pin, Video } from "lucide-react";
import { getConciseTime } from "../../../shared/lib/utils";
import type { Locale } from "../../../shared/types";

const icons = { image: Image, url: Link, code: Code, file: File, video: Video };

type HeaderProps = {
    sourceApp?: string;
    sourceAppIcon?: string | null;
    contentType: string;
    timestamp?: number;
    language?: Locale;
    pinned?: boolean;
    children?: ReactNode;
};

export default function ClipboardItemHeader({
    sourceApp, sourceAppIcon, contentType, timestamp, language, pinned, children
}: HeaderProps) {
    const Icon = icons[contentType as keyof typeof icons] ?? FileText;
    return (
        <div className="item-header">
            <div className="item-app-info">
                {children}
                {pinned && <Pin size={10} style={{ color: "var(--accent-color)", marginRight: -2, flexShrink: 0 }} />}
                {sourceAppIcon
                    ? <img src={sourceAppIcon} className="source-app-icon" alt="" />
                    : <Icon size={14} aria-hidden />}
                <span className="item-app-name">{sourceApp}</span>
            </div>
            <div className="item-timestamp">
                {timestamp != null && language ? getConciseTime(timestamp, language) : null}
            </div>
        </div>
    );
}
