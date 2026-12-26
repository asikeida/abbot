# Abbot 2.0 · Android 桌面预览版

Windows x64 需要 WebView2 Runtime。Linux x86_64 需要 GTK 3、WebKitGTK 4.1 和兼容的 glibc。Linux 压缩包解压后执行 ./abbot。优先使用同目录 platform-tools 内的 ADB，否则查找 PATH。无需 Python。原 Python 项目可从 v1.1.0 签出。

## 首次连接

1. 开启 Android USB 调试，插入数据线并在手机上允许调试。进入目标应用的任务页面，保持竖屏。
2. 在控制台刷新并选择设备，点击“绑定并预览”。该操作只获取当前应用和截图，绿色框表示识别结果。新机型先核对框的位置。
3. 点击开始才会自动操作。点击上限默认为 0，表示不限次数。首次使用建议设为 1。任务记录中“已点击”表示目标区域发生变化，不表示实际到账。
4. 前台应用改变、连续四次识别请求失败、长时间未匹配或点击效果不确定且无法安全复核时暂停。停止会取消后续操作，已经发送的命令不能撤回。保持手机解锁。

### Windows 找不到手机时

Abbot 启动新的 ADB 服务时优先使用 LIBUSB。已有服务会继续使用原来的 USB 后端。若设备列表为空，可在控制台点击“切换 USB 模式并重启 ADB”，等待几秒后刷新。此操作会重启本机共享的 ADB 服务，可能影响其他调试工具。若手机显示未授权，请先解锁并确认 USB 调试请求。自定义了 ADB 服务地址、端口或 ADB_LIBUSB 时，Abbot 会保留现有设置。

## 可选的 DeepSeek 辅助

仅在系统凭据库保存个人 API Key，Linux 需要解锁 Secret Service。测试连接查询模型列表，不发送图片。开启后，连续三次未匹配或点击效果未确认时，会尝试向 DeepSeek 发送缩小至 540 像素宽的完整灰度截图，包括可能出现的通知。请在没有敏感信息的页面使用。每次任务默认最多 5 次，最多可设 30 次，相邻请求至少 30 秒。AI 建议需人工复核，超过 30 秒请重新识别。关闭或隐藏的按钮不能靠猜测定位。

学习默认关闭。开启后仅保存经人工确认、目标区域变化的领奖或关闭按钮裁剪图。候选在后续匹配时仍需确认，开启学习并完成两次额外确认后启用。单独匹配到学习的关闭叉仍需人工确认。每个设备与应用最多 32 张，可在模板库删除。模板保存在应用数据目录 app.abbot.desktop 下。卸载前可在智能识别中清除密钥并删除学习模板。日志仅保留在当前窗口。没有经过实机校准，特别是主题、语言、刘海屏、动态背景。

## 构建

在 Node 22 和 Rust stable 环境执行 npm ci、npm run build、cargo test --locked、cargo build --release --locked。前端类型检查执行 npx vue-tsc --noEmit。Linux 需要 WebKitGTK 4.1、GTK 3、D-Bus 开发库。Windows 用 MSVC 和 WebView2。产物为 target/release/abbot 或 abbot.exe。

Windows 安装包构建时将 abbot.exe 命名为 app/Abbot.exe，复制 Abbot.ico 到 app/，将官方 adb.exe、AdbWinApi.dll、AdbWinUsbApi.dll 和 NOTICE.txt 放进 app/platform-tools/，使用 NSIS 3 编译 setup.nsi。输出在 release/。2.0 预览版与旧版分开安装。

### 识别与复核

右上角的“领取成功”仅用于定位，必须找到右侧叉号才会作为关闭目标。点击后画面变化不足时，程序在本次任务中排除该区域。启用云端辅助且还有额度时，程序会重新截图并跳过本地匹配，请求 AI 复核。遇到倒计时或加载遮罩会等待。AI 返回相同位置、没有可用目标或本次任务累计两次点击效果未确认时暂停。
