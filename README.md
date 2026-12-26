# Abbot 2.0 · Android 桌面预览版

Windows x64 需要 WebView2 Runtime。Linux x86_64 需要 GTK 3、WebKitGTK 4.1 和兼容的 glibc。Linux 压缩包解压后执行 ./abbot。优先使用同目录 platform-tools 内的 ADB，否则查找 PATH。无需 Python。原 Python 项目可从 v1.1.0 签出。

## 首次连接

1. 开启 Android USB 调试，插入数据线并在手机上允许调试。进入目标应用的任务页面，保持竖屏。
2. 在控制台刷新并选择设备，点击“绑定并预览”。该操作只获取当前应用和截图，绿色框表示识别结果。新机型先核对框的位置。
3. 点击开始才会自动操作。默认上限两次，0 为不限。首次使用建议设为 1。任务记录中“已点击”表示目标区域发生变化，不表示实际到账。
4. 前台应用改变、连续四次识别请求失败、长时间未匹配或点击效果不确定时暂停。停止会取消后续操作，已经发送的命令不能撤回。保持手机解锁。

## 可选的 DeepSeek 辅助

仅在系统凭据库保存个人 API Key，Linux 需要解锁 Secret Service。测试连接查询模型列表，不发送图片。开启后连续三次未匹配才会尝试向 DeepSeek 发送缩小至 540 像素宽的完整灰度截图，包括可能出现的通知。请在没有敏感信息的页面使用。每次任务默认最多 5 次，最多可设 30 次，相邻请求至少 30 秒。AI 建议需人工复核，超过 30 秒请重新识别。关闭或隐藏的按钮不能靠猜测定位。

学习默认关闭。开启后仅保存经人工确认、目标区域变化的领奖按钮裁剪图。候选在后续匹配时仍需确认，两次额外确认后自动使用。每个设备与应用最多 32 张，可在模板库删除。模板保存在应用数据目录 app.abbot.desktop 下。卸载前可在智能识别中清除密钥并删除学习模板。日志仅保留在当前窗口。没有经过实机校准，特别是主题、语言、刘海屏、动态背景。

## 构建

在 Node 22 和 Rust stable 环境执行 npm ci、npm run build、cargo test --locked、cargo build --release --locked。前端类型检查执行 npx vue-tsc --noEmit。Linux 需要 WebKitGTK 4.1、GTK 3、D-Bus 开发库。Windows 用 MSVC 和 WebView2。产物为 target/release/abbot 或 abbot.exe。

Windows 安装包构建时将 abbot.exe 命名为 app/Abbot.exe，复制 Abbot.ico 到 app/，将官方 adb.exe、AdbWinApi.dll、AdbWinUsbApi.dll 和 NOTICE.txt 放进 app/platform-tools/，使用 NSIS 3 编译 setup.nsi。输出在 release/。2.0 预览版与旧版分开安装。
