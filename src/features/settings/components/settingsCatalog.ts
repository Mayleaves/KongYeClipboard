import type { Locale } from "../../../shared/types";
import type { SettingsSection } from "../../../shared/store/uiStore";
import { generalOptions } from "./groups/generalOptions";
import { clipboardOptions } from "./groups/clipboardOptions";

export type Caption = [string, string, string];
export interface SettingOption {
  key: string;
  section: SettingsSection;
  label: Caption;
  hint: Caption;
}

export function caption(text: Caption, language: Locale) {
  return text[language === "zh" ? 0 : language === "tw" ? 1 : 2];
}

const defaultApps: [string, Caption][] = [
  ["text", ["文本", "文字", "Text"]],
  ["image", ["图片", "圖片", "Images"]],
  ["video", ["视频", "影片", "Videos"]],
  ["code", ["代码", "程式碼", "Code"]],
  ["url", ["网页链接", "網頁連結", "Web links"]]
];

export const appOptions = defaultApps.map<SettingOption>(([key, label]) => ({
  key, section: "apps", label,
  hint: ["选择打开这类记录的程序", "選擇開啟這類紀錄的程式", "Choose an app for this type"]
}));

export const settingsCatalog: SettingOption[] = [
  ...clipboardOptions, ...generalOptions, ...appOptions,
  {key: "data_path", section: "data",
    label: ["数据文件夹", "資料夾位置", "Data folder"],
    hint: ["存放历史、附件和设置。更换位置将迁移数据并重启空叶。", "存放歷史、附件及設定。變更位置後會搬移資料並重新啟動空葉。", "Stores history, attachments and settings. Moving them restarts the app."]},
  {key: "reset", section: "data",
    label: ["恢复默认设置", "還原預設設定", "Reset settings"],
    hint: ["重置偏好和自定义快捷键。操作前会再次确认。", "重設偏好和自訂快速鍵。操作前會再次確認。", "Reset preferences and shortcuts. You will be asked to confirm."]}
];

export const optionsByKey = new Map(settingsCatalog.map(option => [option.key, option]));
