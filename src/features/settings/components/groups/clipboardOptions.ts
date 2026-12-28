import type { SettingOption } from "../settingsCatalog";

export const clipboardOptions: SettingOption[] = [
    {
        key: "persistent", section: "history",
        label: ["退出后保留历史", "結束後保留歷史", "Keep history after exit"],
        hint: ["关闭后，退出时只清除新记录，保留旧记录。",
            "關閉後，結束時只清除新紀錄，保留舊紀錄。",
            "Save new entries on this device. When off, new entries expire on exit. Saved history stays intact."]
    },
    {
        key: "persistent_limit_enabled", section: "history",
        label: ["限制历史条数", "限制歷史筆數", "Limit saved history"],
        hint: ["超限先删最旧记录，置顶和带标签的除外。",
            "超限先刪最舊紀錄，釘選和有標籤的除外。",
            "When saving a new entry, remove the oldest entries over the limit. Pinned and tagged entries are exempt."]
    },
    {
        key: "persistent_limit", section: "history",
        label: ["保留上限", "保留上限", "Maximum entries"],
        hint: ["50～99999 条，下次保存时删除超出的旧记录。",
            "50～99999 筆，下次儲存時刪除超出的舊紀錄。",
            "Enter 50 to 99,999. Lowering the limit removes excess entries the next time a new entry is saved."]
    },
    {
        key: "capture_files", section: "history",
        label: ["记录复制的文件", "記錄檔案路徑", "Remember copied files"],
        hint: ["保存文件位置，方便再次粘贴。原文件移动或删除后记录可能失效。",
            "關閉後仍會記錄常見格式的圖片。",
            "Remember file paths for pasting later. Common image formats are still captured when this is off."]
    },
    {
        key: "capture_rich_text", section: "history",
        label: ["保留文字格式", "保留文字格式", "Keep text formatting"],
        hint: ["左键粘贴纯文本，右键保留颜色、粗体等。",
            "左鍵貼上純文字，右鍵保留顏色、粗體等。",
            "Save colors, bold text and other formatting. Left-click to paste plain text or right-click to keep formatting."]
    },
    {
        key: "rich_text_snapshot_preview", section: "history",
        label: ["富文本快照", "格式文字快照", "Preview formatted text as an image"],
        hint: ["用图片预览，稍占内存，粘贴格式不变。",
            "用圖片預覽，稍占記憶體，貼上格式不變。",
            "Render formatted text as images in the list and hover preview. This uses more memory without changing what you paste."]
    },
    {
        key: "deduplicate", section: "history",
        label: ["合并重复记录", "合併重複紀錄", "Merge duplicates"],
        hint: ["相同内容只留一条，队列保留每次复制。",
            "相同內容只留一筆，佇列保留每次複製。",
            "Copying the same content again updates its existing entry. The paste queue still keeps every copy."]
    },
    {
        key: "clean_link_tracking", section: "history",
        label: ["清理链接追踪参数", "清除連結追蹤參數", "Remove link tracking parameters"],
        hint: ["单独复制网址时生效，Ctrl+V 也用新链接。",
            "單獨複製網址時生效，Ctrl+V 也用新連結。",
            "Remove common tracking parameters such as utm_source from a copied URL. Ctrl+V also pastes the cleaned link."]
    },
    {
        key: "merge_pdf_lines", section: "history",
        label: ["合并 PDF 段内换行", "合併 PDF 段內換行", "Join wrapped PDF lines"],
        hint: ["仅限支持的阅读器，直接粘贴也保留空行和列表。",
            "僅限支援的閱讀器，直接貼上也保留空行和清單。",
            "Join lines copied from supported PDF readers, including when pasting directly. Keep blank lines and lists."]
    },
    {
        key: "auto_hide_tags", section: "history",
        label: ["隐藏标签", "隱藏標籤", "Hide tags until editing"],
        hint: ["仅编辑时显示，仍可按标签筛选。",
            "僅編輯時顯示，仍可依標籤篩選。",
            "Show tags only while editing them. You can still filter by existing tags."]
    },
    {
        key: "pinned_collapsed", section: "history",
        label: ["折叠置顶记录", "收合釘選紀錄", "Collapse pinned entries"],
        hint: ["收起为一行，点击展开。",
            "收合為一列，點選即可展開。",
            "Group pinned entries into one row. Click the row to see them."]
    },
    {
        key: "paste_method", section: "paste",
        label: ["粘贴方式", "貼上方式", "Paste method"],
        hint: ["游戏逐字输入需管理员，图片和视频只用 Ctrl+V。",
            "遊戲逐字輸入需管理員，圖片和影片只用 Ctrl+V。",
            "Choose a shortcut the target app accepts. Game mode types text and requires admin access. Images and videos always use Ctrl+V."]
    },
    {
        key: "delete_after_paste", section: "paste",
        label: ["粘贴后删除记录", "貼上後刪除紀錄", "Delete after pasting"],
        hint: ["从空叶粘贴即永久删除，置顶和带标签的也删。",
            "從空葉貼上即永久刪除，釘選和有標籤的也刪。",
            "Pasting from the app permanently deletes the history entry, even if it is pinned or tagged."]
    },
    {
        key: "move_to_top_after_paste", section: "paste",
        label: ["粘贴或点击操作后移到最前", "貼上或點選操作後移到最前", "Move to top after pasting or using a card action"],
        hint: ["记录移到所在分组最前。粘贴后删除优先。",
            "紀錄移到所在分組最前。貼上後刪除優先。",
            "Move the entry to the top of its group. Delete after pasting takes priority."]
    },
    {
        key: "quick_paste_enabled", section: "paste",
        label: ["数字快捷粘贴", "數字快速貼上", "Paste by number"],
        hint: ["Ctrl+Shift+1～9、0 对应前十条非置顶记录。",
            "Ctrl+Shift+1～9、0 對應前十筆未釘選紀錄。",
            "Use Ctrl+Shift+1 through 9 for the first nine unpinned entries, or Ctrl+Shift+0 for the tenth."]
    },
    {
        key: "sequential_mode", section: "paste",
        label: ["连续复制和粘贴", "連續複製與貼上", "Sequential copy and paste"],
        hint: ["按复制顺序入队，关闭时清空队列，保留历史。",
            "依複製順序排隊，關閉時清空佇列，保留歷史。",
            "Queue each new copy in order. Turning this off clears the pending queue and keeps your history."]
    },
    {
        key: "sequential_hotkey", section: "paste",
        label: ["连续粘贴快捷键", "連續貼上快速鍵", "Paste next shortcut"],
        hint: ["每按一次粘贴队首一条，Ctrl+V 照常使用。",
            "每按一次貼上佇列第一筆，Ctrl+V 照常使用。",
            "In sequential mode, press once per queued entry in the target window. Ctrl+V still works as usual."]
    },
    {
        key: "rich_paste_hotkey", section: "paste",
        label: ["带格式粘贴快捷键", "保留格式貼上快速鍵", "Paste with formatting shortcut"],
        hint: ["粘贴第一条历史记录，保留已保存的格式。",
            "貼上第一筆歷史紀錄，保留已儲存的格式。",
            "Paste the first history entry, including saved formatting when available."]
    },
    {
        key: "hotkey", section: "shortcuts",
        label: ["显示或隐藏面板", "顯示或隱藏面板", "Show or hide the panel"],
        hint: ["先关闭 Win+V，再点击改键。Esc 取消。",
            "先關閉 Win+V，再點選改鍵。Esc 取消。",
            "Click the keys and press a new combination. Esc cancels. Turn off Win+V below before changing it."]
    },
    {
        key: "use_win_v_shortcut", section: "shortcuts",
        label: ["用 Win+V 打开空叶", "用 Win+V 開啟空葉", "Open the app with Win+V"],
        hint: ["运行时取代系统面板，关闭后恢复原快捷键。",
            "執行時取代系統面板，關閉後恢復原快速鍵。",
            "While the app runs, Win+V opens it instead of Windows clipboard history. Turn this off to restore the previous shortcut."]
    },
    {
        key: "disable_hotkeys_fullscreen", section: "shortcuts",
        label: ["全屏时暂停快捷键", "全螢幕時暫停快速鍵", "Pause shortcuts in full screen"],
        hint: ["退出全屏自动恢复，Win+V 始终可用。",
            "離開全螢幕自動恢復，Win+V 仍可使用。",
            "Pause shortcuts while another app is full screen and resume them afterward. Win+V stays available."]
    },
    {
        key: "privacy_protection", section: "privacy",
        label: ["遮挡敏感内容", "遮住敏感內容", "Mask sensitive content"],
        hint: ["自动标记敏感文字，关闭后旧记录也显示原文。",
            "自動標記敏感文字，關閉後舊紀錄也顯示原文。",
            "Flag sensitive text on copy and mask it in the list and previews. Turning this off also reveals previously flagged text."]
    },
    {
        key: "privacy_protection_kinds", section: "privacy",
        label: ["自动识别类型", "自動辨識類型", "Built-in detection"],
        hint: ["只检查新复制的短文本，不扫描历史。",
            "只檢查新複製的短文字，不掃描歷史。",
            "Choose what to detect in newly copied short text. Changes do not rescan existing history."]
    },
    {
        key: "privacy_protection_custom_rules", section: "privacy",
        label: ["自定义识别规则", "自訂辨識規則", "Custom detection rules"],
        hint: ["每行一条正则，匹配即标为敏感，跳过无效规则。",
            "每行一條正規表示式，符合即標記，無效略過。",
            "Enter one regular expression per line. Any match flags the new text as sensitive. Invalid expressions are skipped."]
    }
];
