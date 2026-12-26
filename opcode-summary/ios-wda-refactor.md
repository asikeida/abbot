# iOS(WebDriverAgent) 后端改造总结

日期：2026-10-15
项目：abbot 广告循环领取脚本

## 一、改造目标

原先脚本只支持 Android（adb）。本次改造引入**设备抽象层**，使同一套
"截图 → 模板匹配 → 点击"循环逻辑可以跑在 iPhone 上（方案 A：WebDriverAgent）。

## 二、文件变化

| 文件 | 变化 |
|---|---|
| `device.py` | **新增**。设备抽象层：`BaseDevice` / `AdbDevice` / `WdaDevice` / `open_device()` |
| `vision.py` | **精简**。只保留与设备无关的模板匹配（`relative_roi` / `scale_candidates` / `load_tpl` / `find` / `center`）；adb 相关代码全部迁到 `device.py` |
| `main.py` | 设备调用改为 `dev.shot()/tap()/key_back()`；新增 `pick_backend()` 双后端自检；新增 `--backend/--wda-url/--bundle-id` 参数；点击失败改为告警不崩溃（`safe_tap`） |
| `test_device.py` | **新增**。设备层纯逻辑单测（tap payload、后端选择、WDA 守卫等） |
| `requirements.txt` | 增加 iOS 路线说明（Python 依赖不变，仍只有 opencv + numpy） |

## 三、设备接口约定

`device.py` 中两个后端实现同一套最小接口：

- `shot()`：截屏返回 BGR ndarray，内置 3 次重试，最终失败抛 `DeviceError`
- `tap(x, y)`：坐标点击
- `key_back()`：Android=返回键；iOS=**重新拉起目标 App**（iOS 无系统返回键）
- `keep_screen_on()` / `restore_screen()`：亮屏保活 / 退出恢复

WDA 后端实现要点：`GET /screenshot`（base64 PNG）、W3C actions 坐标点击、
`POST /wda/apps/launch` 拉起 App；只用标准库 `urllib`，无新增依赖。

## 四、使用方法

```bash
# Android（默认，自动探测，行为与原来一致）
./run.sh

# iPhone（WDA 跑起来之后）
./run.sh --backend wda --bundle-id com.example.targetapp
```

## 五、iPhone 侧前置条件（一次性）

1. Mac + Xcode 把 WebDriverAgent 签名安装到 iPhone
   （免费 Apple ID 证书 7 天过期需重签；付费账号一年）
2. Linux 安装 `pip install tidevice`，USB 连接并"信任"
3. 启动并转发端口：
   ```bash
   tidevice xctest -B com.facebook.WebDriverAgentRunner.xctrunner
   tidevice wdaproxy 8100
   ```
4. 手机解锁，并把「设置→显示与亮度→自动锁定」设为「永不」
   （iOS 没有 `svc power stayon` 等价物，锁屏后无法自动唤醒）

## 六、切换到 iPhone 还需要做的事

- **重做模板**：`templates/` 下三张模板截自 Android 版 App（1080 宽）。
  iOS 版 App UI/分辨率不同，需在 iPhone 上截图重新裁剪同名替换。
  ROI 与缩放自适应逻辑按屏幕比例工作，无需改代码。
- **确认目标 App 有 iOS 版**。
- 落地页退出策略：iOS 靠 `--bundle-id` 重新拉起 App，等价于"回到正轨"，
  无法像 Android 那样逐层返回。

## 七、验证情况

- `test_adaptive_matching` 5 项 + `test_device` 9 项，共 14 项全部通过
- 无设备时 `--backend auto` 输出友好中文提示并以退出码 1 结束
- Android 真机路径代码原样迁移，此前已在线验证过（累计 123 次点击稳定运行）

## 八、后续优化（2026-10-15 第二轮）

| # | 优化 | 类型 |
|---|---|---|
| 1 | 离线日志限流：截图连续失败首次立即告警，之后每约 60s 一条（此前一夜刷 364 条） | 日志 |
| 2 | 修复 `wait_for_popup` 全程截图失败时 `img2=None` 导致 `cv2.imwrite` 崩溃的隐患 | Bug |
| 3 | 模板缩放缓存 `scaled_tpl()`：同尺寸 resize 只做一次 | 性能 |
| 4 | **上次命中尺度优先 + 达阈值即返回**：命中帧从全尺度扫描（15 次 matchTemplate）降到 1~3 次 | 性能 |
| 5 | `find_reward` 明确命中（≥0.90）直接返回，不再比对另一配色模板（弹窗只有一个按钮） | 性能 |
| 6 | SIGTERM 转为 KeyboardInterrupt：`kill <pid>` 也能走 finally 恢复 `stayon` 状态 | 健壮性 |
| 7 | `setup_logging` 幂等，测试中重复调用不再叠加 handler | 质量 |
| 8 | `cv2` 移到模块顶层导入；`run.sh` 加 `PYTHONUNBUFFERED=1` | 质量 |
| 9 | `capture.py` 复用 device 层（重试/建目录/友好报错），消除重复 adb 代码 | 重构 |

**识别性能实测**（1080×2400 合成帧）：

- 命中帧：571 ms → **63 ms**（约 9 倍）
- 空等帧：约 590 ms（保持全尺度兜底，不牺牲检出率）

正确性说明：#4/#5 只是调整尝试顺序与短路，任一尺度达到阈值即命中，
空等帧仍全量扫描，漏检/误检阈值均未变化；16 项单测全部通过，
其中新增 `test_scaled_template_is_cached`、`test_setup_logging_idempotent`。

