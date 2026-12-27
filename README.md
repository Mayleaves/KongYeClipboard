<p align="center">
  <img src="landing/logo.png" alt="" width="76" height="76">
</p>

<h1 align="center">空叶剪切板</h1>

<p align="center">
  Windows 10 / 11 剪贴板管理器<br>
  搜索截图里的文字，选中多条图文，按你指定的顺序逐条粘贴。
</p>

<p align="center">
  <a href="https://github.com/Mayleaves/KongYeClipboard/releases/latest"><strong>下载 Windows 版</strong></a> ·
  <a href="#快速上手">快速上手</a> ·
  <a href="#从源码构建">从源码构建</a> ·
  <a href="https://github.com/Mayleaves/KongYeClipboard/issues">反馈问题</a>
</p>

## 软件截图

<p align="center">
  <a href="docs/screenshots/history.png"><img src="docs/screenshots/history.png" width="30%" alt="窄窗口下的剪贴板历史，包含搜索框、分类、来源应用和标签"></a>
  &nbsp;
  <a href="docs/screenshots/batch.png"><img src="docs/screenshots/batch.png" width="65%" alt="宽窗口的双列列表，三条图文按点选顺序编号，底部可复制、入队或删除"></a>
</p>

窄窗口适合放在文档旁边。切到宽窗口，记录从左到右排成两列。进入多选后，文字换行和图片位置保持不变，右下角的数字表示选中顺序。

> 截图使用示例数据，展示 `main` 分支的界面。已发布版本的功能以 [发行说明](https://github.com/Mayleaves/KongYeClipboard/releases) 为准。

## 快速上手

1. 在[下载页](https://github.com/Mayleaves/KongYeClipboard/releases/latest)选择 Windows x64 安装包 `-setup.exe`，或完整解压免安装版 `.zip`，保留同目录的 DLL，运行 `空叶剪切板.exe`。
2. 复制一段文字或截图，按 <kbd>Alt+C</kbd> 打开面板。习惯用 <kbd>Win+V</kbd> 的话，可在「设置 → 快捷键」开启「用 Win+V 打开空叶」。
3. 点击记录即可粘贴，也可以用 <kbd>↑</kbd> 和 <kbd>↓</kbd> 选择，再按 <kbd>Enter</kbd> 粘贴到目标窗口。

### 从截图里找文字

只记得截图里的一句话？在面板里按 <kbd>Ctrl+F</kbd> 或 <kbd>/</kbd>，输入其中几个字。空叶通过 Windows 本地 OCR 识别图片，已有截图会在后台逐步建立索引，带敏感标签的图片会跳过。找到截图后，可以悬停预览，或点识别按钮选取文字。

### 一次选好，逐条粘贴

比如要把上图中的展签、清晨照片和日落照片依次放进文档，先点「多选」，按所需顺序点击三张卡片，再点「入队」。回到文档，每按一次 <kbd>Alt+V</kbd> 就粘贴下一条。若快捷键被占用，以面板显示的组合键为准。

| 想做什么 | 操作 |
| --- | --- |
| 把几段文字合并到一起 | 按顺序多选文字，点「复制」，各段之间自动换行 |
| 边收集边粘贴 | 打开「连续粘贴」，用 <kbd>Ctrl+C</kbd> 依次复制，按复制顺序入队 |
| 连选一段记录 | 按住 <kbd>Ctrl</kbd> 点击第一条，再按住 <kbd>Shift</kbd> 点击最后一条 |
| 快速粘贴最近的记录 | 开启「数字快捷粘贴」，按住 <kbd>Ctrl+Shift</kbd> 再按数字键。1～9 对应前九条未置顶记录，0 对应第十条 |

连续粘贴时，<kbd>Ctrl+V</kbd> 仍然可用。清空队列不会删除历史记录。

## 整理与设置

- **查找和整理**　按内容、类型或标签筛选，置顶常用记录。可将文字或图片贴在桌面上，也可把记录拖到支持拖放的应用中。
- **预览和粘贴**　网址可以直接打开，代码和 JSON 支持语法高亮。开启「保留文字格式」后，左键粘贴纯文本，右键保留原有格式。
- **复制时清理**　可分别开启网址追踪参数清理和 PDF 段内断行合并。处理成功后，整理好的纯文本会写回系统剪贴板。
- **历史与隐私**　历史默认保存在本机。「复制与记录」可设置保留上限，置顶和带标签的记录不计入自动清理范围。「隐私保护」可设置敏感内容遮挡和识别规则。
- **轻量模式**　在托盘菜单切换到「仅记录」，空叶会释放主界面并继续在后台记录复制的内容。
- **外观与快捷键**　支持浅色、深色、跟随系统和紧凑模式。可调节字号，也可在全屏时暂停其他快捷键，保留 <kbd>Win+V</kbd>。
- **设置搜索**　在搜索框输入「去重」等关键词可直接跳转。「本次改动」会列出这次打开设置后修改过的选项。

<p align="center">
  <a href="docs/screenshots/settings.png"><img src="docs/screenshots/settings.png" width="680" alt="深色模式的设置页，左侧是搜索和分类，右侧是外观与语言设置及列表预览"></a>
</p>

### 升级与数据目录

升级前请退出旧版。如果旧版关闭了历史保存，请先置顶需要保留的新记录或为它们添加标签。安装版和免安装版默认共用同一用户数据目录，程序旁已有 `data` 文件夹时优先使用该目录。在「设置 → 数据与重置」可以查看或迁移数据文件夹。

## 从源码构建

项目使用 Tauri 2、Rust、React 19、TypeScript 和 SQLite。请在 Windows 上准备 Node.js 20.19+ 或 22.12+、Rust、Visual Studio C++ 构建工具及 WebView2。

```powershell
npm ci
npm run tauri:dev        # 启动桌面应用和 Vite 开发服务器
npm run build            # 检查 TypeScript 并构建前端
npm run tauri:build      # 生成安装版和免安装 ZIP
```

构建产物位于 `artifacts/release/`。只需要一种格式时，可运行 `npm run build:installer` 或 `npm run build:portable`。在项目根目录运行 `cargo test --manifest-path src-tauri/Cargo.toml` 可执行 Rust 测试。

## 致谢与许可

空叶剪切板基于 [eq1024/WinPaste](https://github.com/eq1024/WinPaste) 修改，保留原作者 LongDz 的版权声明，按 [GPL-3.0-or-later](LICENSE) 发布。灵感来源于 [Tiez](https://github.com/jimuzhe/tiez-clipboard)。
