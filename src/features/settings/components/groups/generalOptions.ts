import type { SettingOption } from "../settingsCatalog";

export const generalOptions: SettingOption[] = [
    {
        key: "autostart", section: "general",
        label: ["开机自启", "開機自動啟動", "Start at sign-in"],
        hint: ["登录 Windows 后在后台运行。管理员自启可向管理员窗口粘贴。",
            "登入 Windows 後在背景執行。管理員自啟可貼到管理員視窗。",
            "Start in the background at sign-in. Choose Administrator to paste into elevated windows."]
    },
    {
        key: "silent_start", section: "general",
        label: ["静默启动", "靜默啟動", "Start hidden"],
        hint: ["手动启动时隐藏面板，按快捷键打开。", "手動啟動時隱藏面板，按快速鍵開啟。",
            "Keep the panel hidden even when launched manually. Use the shortcut to show it."]
    },
    {
        key: "hide_tray_icon", section: "general",
        label: ["隐藏托盘图标", "隱藏系統匣圖示", "Hide tray icon"],
        hint: ["隐藏后仍可用快捷键打开面板。", "隱藏後仍可用快速鍵開啟面板。",
            "Hide the icon in the notification area. The shortcut still opens the panel."]
    },
    {
        key: "restart_as_admin", section: "general",
        label: ["以管理员身份重启", "以系統管理員身分重啟", "Restart as administrator"],
        hint: ["方便粘贴到管理员窗口，不影响自启。", "可貼到系統管理員視窗，不影響自動啟動。",
            "Restart the app to paste into elevated windows. Startup settings stay the same."]
    },
    {
        key: "edge_docking", section: "general",
        label: ["贴边隐藏", "靠邊隱藏", "Hide at screen edges"],
        hint: ["拖到屏幕边缘收起，鼠标移过去展开。", "拖到螢幕邊緣收起，滑鼠移過去展開。",
            "Drag the panel to an edge to tuck it away. Hover there to show it."]
    },
    {
        key: "popup_position", section: "general",
        label: ["面板位置", "面板位置", "Panel position"],
        hint: ["用快捷键打开时，跟随光标、鼠标或居中。",
            "用快速鍵開啟時，跟隨游標、滑鼠或置中。",
            "Open near the text caret, near the mouse pointer or in the center of the screen."]
    },
    {
        key: "show_scroll_top_button", section: "general",
        label: ["回到顶部按钮", "回到頂端按鈕", "Back to top button"],
        hint: ["向下滚动历史列表后显示。", "向下捲動歷史清單後顯示。",
            "Show a shortcut to the top after you scroll down the history list."]
    },
    {
        key: "tag_manager_enabled", section: "general",
        label: ["标签管理按钮", "標籤管理按鈕", "Show tag manager"],
        hint: ["显示在工具栏，关闭后保留已有标签。", "顯示在工具列，關閉後保留現有標籤。",
            "Show the tag manager on the toolbar. Hiding it keeps existing tags."]
    },
    {
        key: "sticky_enabled", section: "general",
        label: ["桌面贴图", "桌面貼圖", "Desktop notes"],
        hint: ["把复制的文字或图片固定在桌面。", "將複製的文字或圖片固定在桌面。",
            "Pin text or images from history to your desktop for quick reference."]
    },
    {
        key: "sound_enabled", section: "general",
        label: ["启用提示音", "啟用提示音", "Enable sounds"],
        hint: ["记录新内容时响一声，关闭后粘贴也静音。", "記錄新內容時響一聲，關閉後貼上也會靜音。",
            "Play a sound when a copy is recorded. Turning this off also mutes paste sounds."]
    },
    {
        key: "sound_volume", section: "general",
        label: ["提示音量", "提示音量", "Sound volume"],
        hint: ["同时调整复制和粘贴的音量。", "同時調整複製和貼上的音量。",
            "Enable sounds to adjust the volume for both copy and paste."]
    },
    {
        key: "sound_paste_enabled", section: "general",
        label: ["粘贴提示音", "貼上提示音", "Paste sound"],
        hint: ["粘贴时响两声，与复制区分。", "貼上時響兩聲，方便與複製區分。",
            "With sounds enabled, play a double tone on paste."]
    },
    {
        key: "color_mode", section: "appearance",
        label: ["颜色模式", "色彩模式", "Color mode"],
        hint: ["选择跟随系统时，随 Windows 切换明暗。", "選擇跟隨系統時，隨 Windows 切換明暗。",
            "Choose light or dark, or follow Windows automatically."]
    },
    {
        key: "language", section: "appearance",
        label: ["界面语言", "介面語言", "Language"],
        hint: ["切换后立即生效。", "切換後立即生效。",
            "Change the language of menus, buttons and settings immediately."]
    },
    {
        key: "vibrancy_enabled", section: "appearance",
        label: ["毛玻璃背景", "毛玻璃背景", "Translucent background"],
        hint: ["系统支持时显示半透明效果，关闭后用纯色。", "系統支援時顯示半透明效果，關閉後改用純色。",
            "Use a translucent backdrop where supported. Turn off for a solid background."]
    },
    {
        key: "window_shadow_enabled", section: "appearance",
        label: ["开启阴影", "開啟陰影", "Enable window shadows"],
        hint: ["在主窗口和悬停预览周围显示阴影。", "在主視窗和懸停預覽周圍顯示陰影。",
            "Show shadows around the main window and hover previews."]
    },
    {
        key: "show_source_app_icon", section: "appearance",
        label: ["来源应用图标", "來源程式圖示", "Show source app icons"],
        hint: ["关闭后改用文字、图片等类型图标。", "關閉後改用文字、圖片等類型圖示。",
            "In the full list, show the source app icon when available. Turn off to use the content type icon."]
    },
    {
        key: "show_type_badge", section: "appearance",
        label: ["显示类型标记", "顯示類型標記", "Show type badges"],
        hint: ["用彩色标记区分文字、图片、链接等。", "用彩色標記區分文字、圖片、連結等。",
            "Use colored badges to identify text, images, links and other content."]
    },
    {
        key: "compact_mode", section: "appearance",
        label: ["紧凑模式", "精簡模式", "Compact mode"],
        hint: ["隐藏来源，每条文字最多显示两行。", "隱藏來源，每筆文字最多顯示兩行。",
            "Hide the source line and show up to two lines of text per entry to fit more items."]
    },
    {
        key: "clipboard_item_font_size", section: "appearance",
        label: ["正文字号", "內文字級", "Entry text size"],
        hint: ["调整历史列表中的文字大小。", "調整歷史清單中的文字大小。",
            "Adjust the text size of entries in the history list."]
    },
    {
        key: "clipboard_tag_font_size", section: "appearance",
        label: ["标签字号", "標籤字級", "Tag text size"],
        hint: ["紧凑模式下，鼠标悬停可查看标签。", "精簡模式下，滑鼠移到紀錄上可查看標籤。",
            "Resize tag text below entries. In compact mode, hover over an entry to see tags."]
    }
];
