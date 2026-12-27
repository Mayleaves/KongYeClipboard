// Run with node scripts/build-icons.mjs. Rasterize each size directly from
// the vector mark so that the small tray and Explorer icons stay legible.
import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

process.chdir(fileURLToPath(new URL("../", import.meta.url)));
const dir = "src-tauri/icons";
const out = "artifacts/icon-frames";
const sizes = [32, 16, 20, 24, 28, 40, 48, 64, 96, 128, 256];
mkdirSync(out, { recursive: true });
execFileSync(process.execPath, [
    "node_modules/@tauri-apps/cli/tauri.js", "icon", dir + "/leaf.svg", "-o", out,
    ...[...sizes, 512].flatMap(size => ["-p", String(size)])
], { stdio: "inherit" });

function png(size) {
    const bytes = readFileSync(`${out}/${size}x${size}.png`);
    if (bytes.readUInt32BE(16) !== size || bytes.readUInt32BE(20) !== size || bytes[24] !== 8 || bytes[25] !== 6) {
        throw new Error(`Expected a ${size}px RGBA icon`);
    }
    return bytes;
}

// ICO directory followed by the original PNG frames. 256px uses a zero size byte.
const header = Buffer.alloc(6 + 16 * sizes.length);
header.writeUInt16LE(1, 2);
header.writeUInt16LE(sizes.length, 4);
let position = header.length;
const frames = sizes.map((size, i) => {
    const bitmap = png(size);
    const entry = 6 + 16 * i;
    header[entry] = header[entry + 1] = size % 256;
    header.writeUInt16LE(1, entry + 4);
    header.writeUInt16LE(32, entry + 6);
    header.writeUInt32LE(bitmap.length, entry + 8);
    header.writeUInt32LE(position, entry + 12);
    position += bitmap.length;
    return bitmap;
});
writeFileSync(dir + "/icon.ico", Buffer.concat([header, ...frames]));
writeFileSync(dir + "/tray.png", png(128));
writeFileSync(dir + "/KongYeClipboard.png", png(512));
writeFileSync("landing/logo.png", png(256));
