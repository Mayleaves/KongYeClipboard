import { invoke } from "@tauri-apps/api/core";

// Each WebView has its own document and native background. Keep the shell
// opaque until Windows confirms that a backdrop is available for this window.
let lastTheme = "";

export function applyWindowTheme(colorMode: "dark" | "light", showAppBorder: boolean, vibrancyEnabled: boolean) {
    const key = [colorMode, showAppBorder, vibrancyEnabled].join("/");
    if (key === lastTheme) return;
    lastTheme = key;
    const elements = [document.documentElement, document.body];
    for (const element of elements) {
        element.classList.add("theme-fluent");
        element.classList.toggle("light-mode", colorMode === "light");
        element.classList.toggle("dark-mode", colorMode === "dark");
        element.classList.toggle("hide-app-border", !showAppBorder);
        element.classList.add("vibrancy-disabled");
    }
    void invoke<boolean>("set_theme", { theme: "fluent", colorMode, showAppBorder, vibrancyEnabled })
        .then(applied => {
            if (lastTheme !== key || !applied || !vibrancyEnabled) return;
            for (const element of elements) element.classList.remove("vibrancy-disabled");
        })
        .catch(() => {
            if (lastTheme === key) lastTheme = "";
        });
}
