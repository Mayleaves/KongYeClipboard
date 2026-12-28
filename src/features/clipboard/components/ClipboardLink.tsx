import { Fragment, useEffect, useState } from "react";
import { Link } from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import { webAddress, type LinkPreview } from "../lib/clipboardLink";

// Prefer wrapping between URL components. Keep the copied text byte-for-byte intact.
function wrapAddress(address: string) {
    if (address.length > 2048) return address;
    return address.split(/(?<=[/?&#])/).map((part, i) =>
        <Fragment key={i}>{i > 0 && <wbr />}{part}</Fragment>);
}

export default function ClipboardLink({ link, entryId }: { link: LinkPreview; entryId?: number }) {
    const [full, setFull] = useState<{ link: LinkPreview; address: string }>();
    useEffect(() => {
        if (!link.truncated || entryId == null) return;
        let cancelled = false;
        void invoke<string>("get_clipboard_content", { id: entryId }).then(content => {
            if (!cancelled && webAddress(content)) setFull({ link, address: content.trim() });
        }).catch(() => {});
        return () => { cancelled = true; };
    }, [entryId, link]);

    const address = full?.link === link ? full.address : link.address + (link.truncated ? "…" : "");
    const showTitle = link.title && link.title !== address;
    return <div className="clipboard-link">
        {showTitle && <div className="clipboard-link-title" dir="auto">{link.title}</div>}
        <div className="clipboard-link-address" dir="ltr">
            {showTitle && <Link className="clipboard-link-icon" aria-hidden="true" />}
            {wrapAddress(address)}
        </div>
    </div>;
}
