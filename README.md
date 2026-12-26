<p align="center">
  <img src="landing/logo.png" alt="空叶剪切板" width="64" height="64">
</p>

<h1 align="center">空叶剪切板</h1>

<p align="center">
  用 <kbd>Win+V</kbd> 打开剪贴板历史，搜索截图里的文字，按复制顺序逐条粘贴。
</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/协议-GPLv3+-orange" alt="License"></a>
  <img src="https://img.shields.io/badge/平台-Windows%2010%20%7C%2011-blue" alt="Platform">
</p>

<p align="center">
  <a href="https://github.com/Mayleaves/KongYeClipboard/releases/latest">下载正式版</a> ·
  <a href="#-功能特性">功能</a> ·
  <a href="#-开发">开发</a>
</p>

---

## ✨ 功能特性

**截图文字搜索**　通过 Windows 本地 OCR 识别图片。悬停可预览，点击识别按钮可选择或复制文字。已有截图在后台逐步建立索引，标为敏感的图片会跳过。

**连续复制和粘贴**　点顶部的编号列表按钮，连续按 <kbd>Ctrl+C</kbd> 复制，在目标窗口每按一次 <kbd>Alt+V</kbd> 粘贴一条。待粘贴数量显示在面板中，清空队列会保留历史。

**记录操作**　拖出记录即可粘贴到支持拖放的目标。网址可一键打开，JSON 和代码预览会按语法分色，类型栏可横向滚动。

**复制时自动整理**　可分别开关网址追踪参数清理和 PDF 段内断行合并。处理成功时会以纯文本写回系统剪贴板。带签名的网址、图片和文件等会受到保护。

**全屏快捷键**　可选择在全屏游戏、视频或演示时暂停其他快捷键，保留 <kbd>Win+V</kbd>。

**轻量模式（仅记录）。** 托盘一键切换：关闭并释放主界面与 WebView，进程以零窗口在后台持续记录剪贴板；需要时随时恢复面板。

**极速搜索。** 按 <kbd>Ctrl+F</kbd> 或 <kbd>/</kbd> 聚焦搜索框。支持按内容、类型、标签筛选。输入即搜，零延迟。

**智能光标追踪。** 通过 Windows UIAutomation 接口精准获取光标位置，即使在 Chrome、VS Code、Electron 等传统 API 失效的自绘引擎应用中也准确定位。面板始终出现在你需要的地方。

**多格式捕获。** 纯文本、富文本 HTML、图片、文件路径、GIF 动图——全部捕获并标注来源应用。图片直接持久化入库，缩略图异步加载，再多图片也流畅不卡；复制文件条目后可直接在记事本、终端等纯文本窗口粘贴为路径列表。

**失效条目管理。** 源文件被移动或删除的图片、文件记录会自动标记「已删除或移动」，不再显示破图；清理历史时可一键「清除全部」或仅清除已失效的记录。

**本地历史和隐私**　历史默认保存在本机，重启后仍可查看。可在剪贴板设置中修改条数上限或关闭持久化。敏感标签支持遮罩，正式版使用 Windows 数据保护接口保护这类记录。

**全键盘操作。** 方向键导航，<kbd>回车</kbd> 粘贴，<kbd>Ctrl+Shift+0-9</kbd> 快速粘贴最近 10 条——无需鼠标。

**置顶与贴图。** 常用条目一键置顶。可将任意内容独立悬浮，切换应用时始终可见。

**Fluent Design 主题。** 深色、浅色或跟随系统。Windows 11 Mica 毛玻璃、Win10 亚克力效果。字体大小、紧凑模式、边框均可自定义。

**多语言。** 简体中文 · English · 繁體中文

## 🎯 使用方式

1. **复制** — 空叶剪切板在后台记录复制的内容。
2. **呼出** — 按 <kbd>Win+V</kbd>（或自定义快捷键），面板跟随光标弹出，不抢焦点。
3. **粘贴** — 方向键导航，输入即搜，<kbd>回车</kbd> 粘贴。

## 📦 安装

从 [正式版下载页](https://github.com/Mayleaves/KongYeClipboard/releases/latest) 选择 Windows 10 / 11 x64 版本。

- **安装版**　运行文件名以 `-setup.exe` 结尾的安装包，按提示安装。
- **免安装版**　完整解压 ZIP，保留同目录的 DLL，运行 `空叶剪切板.exe`。

升级前请退出旧版。仅保存在旧版内存中的记录需要在退出前置顶或添加标签。两种发行包默认使用同一用户数据目录，程序旁已有 `data` 文件夹时优先使用该目录。首次升级到 1.10.0 会开启历史持久化，之后手动关闭的选择会保留。

## 🛠 开发

```bash
# 前置：Node.js 20.19+（或 22.12+）、Rust、Tauri CLI

npm ci
npm run tauri:dev      # 开发模式，热重载 (Vite 端口 1422)
npm run tauri:build    # 构建安装版和免安装 ZIP
npm run build:installer # 仅构建 NSIS 安装包
npm run build:portable # 仅构建免安装 ZIP

# 一键构建产物：
# artifacts/release/空叶剪切板_<版本>_x64-setup.exe
# artifacts/release/空叶剪切板_<版本>_x64.zip

# 仅检查
npx tsc --noEmit       # TypeScript 类型检查
cargo check            # Rust 检查 (在 src-tauri/ 下)
npm run test:e2e       # Playwright e2e 测试
```

## 🏗 架构

| 层 | 技术栈 |
|-------|-------|
| 前端 | React 19 + TypeScript + Vite |
| 状态管理 | Zustand（3 个 Store：history、settings、UI） |
| 样式 | Tailwind CSS + 自定义 Fluent 主题 |
| 后端 | Tauri v2（Rust） |
| 数据库 | SQLite（WAL 模式） |
| 加密 | Windows DPAPI + AES |
| 输入 | `WH_KEYBOARD_LL` / `WH_MOUSE_LL` 底层钩子 |
| 光标定位 | UIAutomation 接口（兼容 Chrome、VSCode、Electron） |
| 打包 | NSIS 安装包 + 免安装 ZIP |

**关键架构决策：**
- **`WS_EX_NOACTIVATE`** 窗口样式——面板弹出不抢焦点
- **SSOT 单一事实源状态机**（Rust）——彻底消除竞态，不再有修饰键卡死
- **非阻塞钩子**——回调即发即忘，繁重任务移交异步 Tokio Worker

## 📄 协议

空叶剪切板基于 [上游项目](https://github.com/eq1024/WinPaste) 修改，保留原作者 LongDz 的版权声明，按 [GPL-3.0-or-later](LICENSE) 发布。灵感来源于 [Tiez](https://github.com/jimuzhe/tiez-clipboard)。

---

<p align="center">
  <sub>以 Rust、Tauri 和对细节的关注构建。</sub>
</p>
