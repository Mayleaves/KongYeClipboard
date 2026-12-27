!include "LogicLib.nsh"
!define KONGYE_DISPLAY_NAME "空叶剪切板"

# ============ 安装器 GUI 初始化前置检测 ============
# "安装前卸载"升级路径会在向导页面阶段直接执行旧版卸载器：
# 旧版卸载器遇到以管理员权限运行的 空叶剪切板 时会中止，导致新安装器
# 报通用的"无法卸载"错误。因此在任何页面显示之前先检测运行中的
# 空叶剪切板：能结束就结束；结束失败（提权运行）则给出明确引导后退出。
# 注意：此函数在钩子文件被 include 时即编译，此时 nsis_tauri_utils 插件
# 目录尚未注册，因此这里使用 NSIS 自带的 nsExec + 系统 tasklist/taskkill，
# 二进制名与 tauri.conf.json 的 mainBinaryName 保持一致（字面量）。
# MUI 已定义 .onGUIInit，通过 MUI_CUSTOMFUNCTION_GUIINIT 挂接（需在
# MUI_LANGUAGE 展开之前定义，本文件 include 位置满足此要求）。
!define MUI_CUSTOMFUNCTION_GUIINIT KongYeGuiInit
Function KongYeGuiInit
  ClearErrors
  ; 用 find 过滤 tasklist 输出：命中时退出码 0，未命中时退出码 1，
  ; 不解析输出文本，避免编码/换行差异。
  nsExec::ExecToStack 'cmd /C tasklist | find /I "空叶剪切板.exe"'
  Pop $0
  ${If} $0 = 0
    MessageBox MB_OKCANCEL|MB_ICONQUESTION "${KONGYE_DISPLAY_NAME} 正在运行。点击「确定」将自动结束进程并继续，点击「取消」中止操作。$\n${KONGYE_DISPLAY_NAME} is running. Click OK to close it and continue, or Cancel to abort." IDOK wp_guiinit_kill IDCANCEL wp_guiinit_cancel
    wp_guiinit_kill:
      nsExec::ExecToStack 'cmd /C taskkill /IM 空叶剪切板.exe /F'
      Pop $0
      ${If} $0 = 0
      ${OrIf} $0 = 128
        Goto wp_guiinit_done
      ${EndIf}
      MessageBox MB_ICONEXCLAMATION|MB_OK "无法结束 ${KONGYE_DISPLAY_NAME} 进程。这通常是因为它以管理员权限运行。请先退出 ${KONGYE_DISPLAY_NAME}（系统托盘图标 -> 右键 -> 退出），然后重新运行本程序。$\n$\nUnable to close ${KONGYE_DISPLAY_NAME}. It is probably running as administrator. Please exit ${KONGYE_DISPLAY_NAME} first (tray icon -> right click -> Exit), then run this installer again."
      Quit
    wp_guiinit_cancel:
      Quit
    wp_guiinit_done:
  ${EndIf}
FunctionEnd

# 检测运行中的 空叶剪切板：先尝试常规结束进程；
# 若无法结束（典型原因：进程以管理员权限运行，非提权的安装/卸载程序无权终止），
# 给出明确引导后中止，而不是生硬地报"无法终止"。
!macro KONGYE_CHECK_RUNNING_AND_KILL idPrefix
  ClearErrors
  nsis_tauri_utils::FindProcessCurrentUser "${MAINBINARYNAME}.exe"
  Pop $0
  ${If} $0 = 0
    IfSilent kill_${idPrefix} 0
    MessageBox MB_OKCANCEL|MB_ICONQUESTION "${KONGYE_DISPLAY_NAME} 正在运行。点击「确定」将自动结束进程并继续，点击「取消」中止操作。$\n${KONGYE_DISPLAY_NAME} is running. Click OK to close it and continue, or Cancel to abort." IDOK kill_${idPrefix} IDCANCEL cancel_${idPrefix}
    kill_${idPrefix}:
      nsis_tauri_utils::KillProcessCurrentUser "${MAINBINARYNAME}.exe"
      Pop $0
      Sleep 500
      ${If} $0 = 0
      ${OrIf} $0 = 2
        Goto killed_${idPrefix}
      ${EndIf}
      IfSilent silent_${idPrefix} 0
      MessageBox MB_ICONEXCLAMATION|MB_OK "无法结束 ${KONGYE_DISPLAY_NAME} 进程。这通常是因为它以管理员权限运行。请先退出 ${KONGYE_DISPLAY_NAME}（系统托盘图标 -> 右键 -> 退出），然后重新运行本程序。$\n$\nUnable to close ${KONGYE_DISPLAY_NAME}. It is probably running as administrator. Please exit ${KONGYE_DISPLAY_NAME} first (tray icon -> right click -> Exit), then run this installer again."
      silent_${idPrefix}:
      Abort
    cancel_${idPrefix}:
      Abort
    killed_${idPrefix}:
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro KONGYE_CHECK_RUNNING_AND_KILL preinstall
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro KONGYE_CHECK_RUNNING_AND_KILL preuninstall
!macroend
