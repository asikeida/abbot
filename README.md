# Abbot 1.1.0

Android 真机截图与界面自动操作工具。Windows 图形界面使用 ADB。命令行另有 WDA 后端。

## 使用

Windows x64 安装后连接手机，开启并授权 USB 调试，进入任务页并保持竖屏。刷新并选中目标设备。默认上限为两次主要按钮点击，0 表示不限。关闭与返回动作不计入上限。首次使用请观察实际点击位置。

源码运行时安装 requirements.txt 中的依赖及系统 ADB。运行 python main.py --backend adb --max 2。图形界面另需 wxPython、six、Pillow，运行 python gui.py。测试用 python -m unittest discover。

## 识别和恢复

按截图宽度相对 1080 的比例缩放，在基准的 70% 至 130% 之间尝试九档尺寸。顶部按钮常规区域未命中时扩大搜索范围，阈值提高到 0.90。模板无法自动适应所有字体、语言、横屏或改版页面。截图和日志仅用于本机排查，分享前检查隐私。

主循环连续六轮截图失败停止，每轮设备层最多尝试三次。连续三次主要按钮点击失败停止。倒计时持续变化超过 90 秒时停止。无匹配时最多返回两次，无视频状态连续退出尝试最多四次。重新开始前检查手机当前页面。

## Windows 构建

在独立构建目录放置 setup.nsi 和微软 VC++ x64 安装包 vc.exe。创建 app 子目录并放入 main.py、device.py、vision.py、gui.py、Abbot.ico 和 templates。解压 CPython 3.12.10 Windows x64 嵌入版至 app，将 numpy 1.26.4、opencv-python-headless 4.10.0.84、wxPython 4.2.2、Pillow 11.3.0、six 1.17.0 对应 Windows x64 兼容 wheel 解压到同一目录。app/platform-tools 下放入 Windows ADB、两项配套 DLL 及 NOTICE.txt。建立 ../outputs 目录并运行 makensis setup.nsi。
