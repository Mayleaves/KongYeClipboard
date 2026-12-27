import { invoke } from "@tauri-apps/api/core";

// Each WebView has its own document and native background. Keep the shell
// opaque until Windows confirms that a backdrop is available for this window.
export interface WindowAppearance {
    colorMode: "dark" | "light";
    windowShadowEnabled: boolean;
    vibrancyEnabled: boolean;
}

let lastTheme: WindowAppearance | undefined;

export function applyWindowTheme({ colorMode, windowShadowEnabled, vibrancyEnabled }: WindowAppearance) {
    if (lastTheme?.colorMode === colorMode && lastTheme.windowShadowEnabled === windowShadowEnabled
        && lastTheme.vibrancyEnabled === vibrancyEnabled) return;

    const previous = lastTheme;
    const request = { colorMode, windowShadowEnabled, vibrancyEnabled };
    lastTheme = request;
    const elements = [document.documentElement, document.body];
    for (const element of elements) {
        element.classList.add("theme-fluent");
        element.classList.toggle("light-mode", colorMode === "light");
        element.classList.toggle("dark-mode", colorMode === "dark");
        if (!vibrancyEnabled || !previous?.vibrancyEnabled || previous.colorMode !== colorMode) {
            element.classList.add("vibrancy-disabled");
        }
    }
    void invoke<boolean>("set_theme", { theme: "fluent", ...request })
        .then(applied => {
            if (lastTheme !== request) return;
            for (const element of elements) element.classList.toggle("vibrancy-disabled", !applied || !vibrancyEnabled);
        })
        .catch(() => {
            if (lastTheme !== request) return;
            lastTheme = undefined;
            for (const element of elements) element.classList.add("vibrancy-disabled");
        });
}
