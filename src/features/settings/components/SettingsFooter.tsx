import { Github } from "lucide-react";
import { openUrl } from "@tauri-apps/plugin-opener";
import type { UpdateModalData } from "../types";

const repository = "Mayleaves/KongYeClipboard";
const repositoryUrl = `https://github.com/${repository}`;
const latestReleaseApi = `https://api.github.com/repos/${repository}/releases/latest`;

interface SettingsFooterProps {
    t: (key: string) => string;
    appVersion: string;
    updateStatus: string;
    setUpdateStatus: (val: string) => void;
    setUpdateModalData: (val: UpdateModalData | null) => void;
}

export default function SettingsFooter({
    t, appVersion, updateStatus, setUpdateStatus, setUpdateModalData
}: SettingsFooterProps) {
    async function checkUpdate() {
        if (updateStatus) return;
        setUpdateStatus(t('checking'));
        try {
            // Fetch latest release info directly from GitHub API
            const response = await fetch(latestReleaseApi);

            if (response.status === 403 || response.status === 429) {
                // GitHub API Rate Limit exceeded
                console.warn('GitHub API rate limit exceeded, opening browser instead');
                setUpdateStatus('');
                openUrl(`${repositoryUrl}/releases/latest`);
                return;
            }

            // GitHub returns 404 until the fork publishes its first release.
            if (response.status === 404) {
                setUpdateStatus(t('no_release_found'));
                setTimeout(() => setUpdateStatus(''), 3000);
                return;
            }

            if (!response.ok) throw new Error('GitHub API unreachable');

            const data = await response.json();
            // GitHub uses tag_name like "v0.3.2"
            const remoteVersion = data.tag_name.replace(/^v/, '');
            const currentVersion = appVersion || '0.0.0';

            const v1 = remoteVersion.split('.').map(Number);
            const v2 = currentVersion.split('.').map(Number);
            let isNewer = false;
            for (let i = 0; i < Math.max(v1.length, v2.length); i++) {
                const num1 = v1[i] || 0;
                const num2 = v2[i] || 0;
                if (num1 > num2) { isNewer = true; break; }
                if (num1 < num2) { break; }
            }

            if (isNewer) {
                setUpdateStatus('');
                // Use release body as release notes
                const notes = data.body || t('no_release_notes');
                // Only offer the installer here, irrespective of release asset order.
                const exeAsset = data.assets?.find((a: { name: string }) => /-setup\.exe$/i.test(a.name));
                if (!exeAsset?.browser_download_url || !/^sha256:[a-f0-9]{64}$/i.test(exeAsset.digest ?? '')) {
                    await openUrl(`${repositoryUrl}/releases/latest`);
                    return;
                }

                setUpdateModalData({
                    version: remoteVersion,
                    notes: notes,
                    downloadUrl: exeAsset.browser_download_url,
                    digest: exeAsset.digest
                });
            } else {
                setUpdateStatus(t('up_to_date'));
                setTimeout(() => setUpdateStatus(''), 3000);
            }
        } catch (err) {
            console.error('Update check failed:', err);
            setUpdateStatus(t('checking_failed'));
            setTimeout(() => setUpdateStatus(''), 3000);
        }
    }

    return <footer className="pref-footer">
        <span>{t('app_name')} {appVersion && 'v' + appVersion}</span>
        <button onClick={checkUpdate} disabled={!!updateStatus}>{updateStatus || t("check_update")}</button>
        <button onClick={() => openUrl(repositoryUrl)} title="GitHub" aria-label="GitHub"><Github size={14} /></button>
    </footer>;
}
