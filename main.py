"""广告循环领取脚本（真机 + 模板匹配，支持 Android/iOS）。

状态自洽循环：
  观看广告(倒计时，右上角「领取成功」左侧仍有「Xs |」时暂不点击)
    ->  倒计时结束（该区域帧间不再变化）-> 点击「领取成功」
    ->  弹窗出现「领取奖励」-> 点击  ->  下一轮

注意：
  1. 弹窗出现时右上角「领取成功」仍然可见，因此必须优先识别弹窗按钮；
  2. Android 广告倒计时期间「领取成功」文字即可被模板匹配到，但按钮并未
     生效，提前点击会触发提前退出弹窗/落地页——必须等倒计时真正结束
     （用「领取成功」左侧条带的帧间差分判断数字是否仍在跳动）。

设备后端见 device.py：
  Android: adb（默认，--backend adb）
  iOS:     WebDriverAgent（--backend wda --bundle-id com.xxx.yyy）
"""

import argparse
import glob
import logging
import logging.handlers
import os
import random
import signal
import sys
import time

import cv2
import device
import vision

HERE = os.path.dirname(os.path.abspath(__file__))
SCREEN_DIR = os.path.join(HERE, "screens")
LOGS_DIR = os.path.join(HERE, "logs")

# 基于原始 1080x2400 画面的比例区域；运行时按实际截图尺寸换算。
ROI_CLAIMED_REL = (730 / 1080, 60 / 2400, 1.0, 230 / 2400)
ROI_REWARD_REL = (0.0, 800 / 2400, 1.0, 1900 / 2400)
CLAIMED_THR = 0.80
REWARD_THR = 0.75
REWARD_SURE_THR = 0.90  # 明确命中：超过即可返回，无需再比对另一配色模板

REWARD_TPLS = ["reward_green.png", "reward_green_and.png", "reward_red.png"]

SHOT_KEEP = 100          # logs/ 下最多保留多少张证据截图
STUCK_KEEP = 20          # screens/ 下最多保留多少张空等截图
STUCK_SHOT_EVERY = 60.0  # 空等期间每隔多少秒存一张现场截图
IDLE_BACK_AFTER = 90.0   # 连续无匹配超过该秒数，按返回键尝试退出直播间/落地页
                         # （正常广告播放期间右上角「领取成功」始终可匹配，
                         #   实测无匹配间隔最长约60s，故90s必定不是正常观看）
IDLE_BACK_EVERY = 45.0   # 之后每隔多少秒再按一次返回（多层弹窗需多次退出）
POPUP_WAIT = 10.0        # 点「领取成功」后等待弹窗出现的秒数
CLAIMED_COOLDOWN = 12.0  # 点「领取成功」未见弹窗后的冷却秒数，避免无效连点
CLAIM_MAX_WAIT = 90.0    # 「领取成功」可见但一直未点击的最长容忍秒数（防误判卡死）
# 倒计时检测：比对「领取成功」左侧条带（数字 Xs 所在区域）的帧间差分。
# 数字每秒跳动 -> 差分明显；倒计时结束 -> 条带静止。不依赖具体像素布局。
COUNTDOWN_BAND = (1.55, 0.08)   # 相对 claimed 框宽：条带 x ∈ [x-1.55w, x-0.08w]
COUNTDOWN_DIFF_THR = 30         # 帧间灰度差超过该值视为变化像素
COUNTDOWN_CHANGE_FRAC = 0.004   # 条带内变化像素占比超过该值 => 倒计时仍在走
COUNTDOWN_BASELINE_DELAY = 1.5  # 首次看到「领取成功」先采一帧基线再判定
# 「当前无新视频」状态：广告任务的视频源暂时没有新内容，此时广告条上的
# 「领取成功」仍然可见并可匹配，但点击永远不会弹窗（实测曾连点300+次无效）。
# 中央文字是状态特征；右上角广告条上方还有一个亮色×关闭按钮，点击可退出。
NOVIDEO_TEXT_THR = 0.70   # 「当前无新视频」文字模板阈值
NOVIDEO_CLOSE_THR = 0.75  # ×关闭按钮模板阈值
NOVIDEO_CLOSE_ROI_REL = (0.6, 0.0, 1.0, 0.12)  # ×按钮搜索区域（右上角）
ESCAPE_TAP_EVERY = 30.0   # 两次退出尝试（点×/返回键）的最小间隔秒数
ESCAPE_BACK_EVERY = 4     # 每第4次尝试改按返回键，避免×失效时死循环
NOPUPUP_ESCAPE_AFTER = 5  # 连续这么多次点「领取成功」都无弹窗时，也走退出逻辑
LOG_MAX_BYTES = 1_000_000
LOG_BACKUPS = 3

log = logging.getLogger("adbot")


def setup_logging():
    if log.handlers:  # 已初始化（如测试中重复调用），避免重复输出
        return
    log.setLevel(logging.INFO)
    fmt = logging.Formatter("%(asctime)s %(levelname)s %(message)s",
                            "%Y-%m-%d %H:%M:%S")
    sh = logging.StreamHandler(sys.stdout)
    sh.setFormatter(fmt)
    log.addHandler(sh)
    fh = logging.handlers.RotatingFileHandler(
        os.path.join(HERE, "run.log"), maxBytes=LOG_MAX_BYTES,
        backupCount=LOG_BACKUPS, encoding="utf-8")
    fh.setFormatter(fmt)
    log.addHandler(fh)


def _adb_hints_or_pick(args):
    """检查 adb 设备；返回 AdbDevice / None(不可用) / False(adb 无设备,可继续探测 wda)。"""
    try:
        devices = device.AdbDevice.list_devices()
    except device.DeviceError as exc:
        if args.backend == "adb":
            log.error("无法调用 adb：%s", exc)
            log.error("请确认已安装 adb 并在 PATH 中，然后重试。")
            return None
        return False  # auto 模式下 adb 不可用，继续试 wda

    if not devices:
        if args.backend == "adb":
            log.error("未检测到任何安卓设备，请依次检查：")
            log.error("  1. 手机已用 USB 线连接电脑，并在手机上开启「开发者选项 → USB 调试」；")
            log.error("  2. 手机上弹出「允许 USB 调试吗？」时点击「允许」；")
            log.error("  3. 数据线支持数据传输（不是只能充电的线）；")
            log.error("  4. 如仍不行，可尝试重新插拔 USB 或执行 `adb kill-server` 后重试。")
            return None
        return False

    if len(devices) > 1:
        log.error("请在图形界面选择一台设备，或仅连接一台手机")
        return None
    unauthorized = [s for s, st in devices if st == "unauthorized"]
    if unauthorized:
        log.error("设备 %s 尚未授权调试。请在手机上点击「允许 USB 调试」"
                  "（可勾选「一律允许」）后重试。", "、".join(unauthorized))
        return None

    bad = [(s, st) for s, st in devices if st != "device"]
    if bad:
        log.error("设备状态异常：%s。请重新插拔 USB 或执行 "
                  "`adb kill-server` 后重试。",
                  "、".join(f"{s}({st})" for s, st in bad))
        return None

    if args.backend == "auto":
        log.info("自动选择后端：adb")
    log.info("已连接设备：%s", "、".join(s for s, _ in devices))
    dev = device.AdbDevice()
    dev.target_serial = devices[0][0]
    return dev


def _pick_wda(args):
    """检查 WDA 并创建 iOS 后端；返回 WdaDevice 或 None。"""
    url = args.wda_url
    if not device.WdaDevice.available(url):
        head = (f"未发现 Android 设备，且无法连接 WDA（{url}）。请依次检查："
                if args.backend == "auto"
                else f"无法连接 WDA（{url}）。请依次检查：")
        log.error("%s", head)
        log.error("  1. iPhone 已用 USB 连接电脑，并在手机上点「信任」；")
        log.error("  2. 已把签过名的 WebDriverAgent 安装到 iPhone；")
        log.error("  3. WDA 已启动且端口已转发到本机，例如：")
        log.error("       tidevice xctest -B com.facebook.WebDriverAgentRunner.xctrunner")
        log.error("       tidevice wdaproxy 8100")
        return None
    if args.backend == "auto":
        log.info("自动选择后端：wda（%s）", url)
    else:
        log.info("WDA 可达：%s", url)
    if not args.bundle_id:
        log.warning("未指定 --bundle-id：卡在落地页时将无法自动返回"
                    "（iOS 无系统返回键，只能靠重新拉起目标 App）。")
    try:
        return device.WdaDevice(base_url=url, bundle_id=args.bundle_id)
    except device.DeviceError as exc:
        log.error("%s", exc)
        return None


def pick_backend(args):
    """根据 --backend 选择设备后端；失败时给出友好提示，返回 None。"""
    if args.backend in ("auto", "adb"):
        picked = _adb_hints_or_pick(args)
        if isinstance(picked, device.AdbDevice):
            return picked
        if picked is None:
            return None
        # False：auto 模式下 adb 无设备，继续尝试 wda
    return _pick_wda(args)


def _trim(dir_path, keep):
    files = sorted(glob.glob(os.path.join(dir_path, "*.png")),
                   key=os.path.getmtime)
    for f in (files[:-keep] if keep else files):
        try:
            os.remove(f)
        except OSError:
            pass


def write_png(path, img):
    ok, data = cv2.imencode(".png", img)
    if ok:
        data.tofile(path)
    return ok

def save_shot(img, tag):
    """每次动作都留一张证据截图，超出上限自动删最旧的。"""
    os.makedirs(LOGS_DIR, exist_ok=True)
    p = os.path.join(LOGS_DIR,
                     f"{tag}_{time.strftime('%H%M%S')}_{int(time.time() * 1000) % 1000:03d}.png")
    write_png(p, img)
    _trim(LOGS_DIR, SHOT_KEEP)
    return p


def save_stuck(img):
    """保存长时间无匹配时的屏幕；自动创建目录，避免静默丢失。"""
    os.makedirs(SCREEN_DIR, exist_ok=True)
    p = os.path.join(SCREEN_DIR, f"stuck_{int(time.time())}.png")
    if not write_png(p, img):
        log.warning("空等截图写入失败: %s", p)
        return None
    _trim(SCREEN_DIR, STUCK_KEEP)
    return p


def clean_all():
    n = 0
    for pat in ("screens/*.png", "logs/*.png"):
        for f in glob.glob(os.path.join(HERE, pat)):
            try:
                os.remove(f)
                n += 1
            except OSError:
                pass
    return n


def find_reward(img):
    best = None
    roi = vision.relative_roi(img, ROI_REWARD_REL)
    scales = vision.scale_candidates(img)
    for t in REWARD_TPLS:
        b = vision.find(t, img, roi, REWARD_THR, scales=scales)
        if b:
            # 弹窗每次只出现一个按钮：明确命中时无需再比对另一配色
            if b[4] >= REWARD_SURE_THR:
                return (t, b)
            if best is None or b[4] > best[1][4]:
                best = (t, b)
    return best


def find_claimed(img):
    roi = vision.relative_roi(img, ROI_CLAIMED_REL)
    scales = vision.scale_candidates(img)
    hit = vision.find("claimed_success.png", img, roi, CLAIMED_THR, scales=scales)
    if hit is not None:
        return hit
    # 高状态栏、挖孔屏或较短的屏幕。扩大搜索时要求更高的匹配度。
    wide = vision.relative_roi(img, (0.52, 0.01, 1.0, 0.15))
    return vision.find("claimed_success.png", img, wide, 0.90, scales=scales,
                       pick_best=True)


def find_novideo_text(img):
    """识别屏幕中央的「当前无新视频」文字。"""
    roi = vision.relative_roi(img, (0.15, 0.40, 0.85, 0.60))
    scales = vision.scale_candidates(img)
    return vision.find("novideo_text.png", img, roi, NOVIDEO_TEXT_THR,
                       scales=scales)


def find_novideo_close(img, claimed_box):
    """找「当前无新视频」界面右上角的×关闭按钮。

    广告条自带的×与该按钮样式相近，但位置在广告条内；此按钮在广告条上方，
    因此要求命中中心高于广告条顶边，排除广告条的干扰。
    """
    roi = vision.relative_roi(img, NOVIDEO_CLOSE_ROI_REL)
    scales = vision.scale_candidates(img)
    hit = vision.find("novideo_close.png", img, roi, NOVIDEO_CLOSE_THR,
                      scales=scales, pick_best=True)
    if hit is None:
        return None
    if vision.center(hit)[1] >= claimed_box[1]:
        return None
    return hit


class CountdownGuard:
    """通过「领取成功」左侧条带的帧间差分判断广告倒计时是否仍在走。

    is_ticking() 每帧调用一次并自动滚动基线：
      返回 (True, True)  条带内容在变 => 倒计时未结束，不能点；
      返回 (False, True) 条带静止     => 可领取；
      返回 (_, False)    尚无可用基线（首帧或命中框位置漂移），
                         本帧已作为新基线，下一帧再判定。
    """

    POS_TOL = 2  # 命中框位置抖动容差(px)，超过则视为画面切换、重采基线

    def __init__(self):
        self.reset()

    def reset(self):
        self._box = None
        self._band = None

    def is_ticking(self, img, box):
        x, y, w, h = box[:4]
        x0 = max(0, x - int(w * COUNTDOWN_BAND[0]))
        x1 = max(0, x - int(w * COUNTDOWN_BAND[1]))
        band = cv2.cvtColor(img[y:y + h, x0:x1], cv2.COLOR_BGR2GRAY)
        prev_box, prev = self._box, self._band
        self._box, self._band = (x, y, w, h), band
        moved = (prev_box is None
                 or abs(prev_box[0] - x) > self.POS_TOL
                 or abs(prev_box[1] - y) > self.POS_TOL
                 or prev_box[2:] != (w, h))
        if moved or prev is None:
            return False, False
        diff = cv2.absdiff(prev, band)
        frac = float((diff > COUNTDOWN_DIFF_THR).mean())
        return frac > COUNTDOWN_CHANGE_FRAC, True


def screen_info(img):
    h, w = img.shape[:2]
    orientation = "竖屏" if h > w else "横屏"
    return w, h, orientation


def safe_tap(dev, x, y):
    """点击失败只告警不崩溃；返回是否成功。"""
    try:
        pause(0)
        dev.tap(x, y)
        return True
    except device.DeviceError as exc:
        log.warning("点击(%d,%d)失败：%s", x, y, exc)
        return False


def attempt_escape(dev, img, claimed_box, tries, reason):
    """退出失效页面：优先点右上角×（要求位于广告条上方），每第4次按返回键。"""
    close = find_novideo_close(img, claimed_box) if claimed_box else None
    if close is not None and tries % ESCAPE_BACK_EVERY:
        x, y = vision.center(close)
        log.warning("%s，点击右上角×关闭（第%d次）", reason, tries)
        return safe_tap(dev, x, y)
    log.warning("%s，按返回键尝试退出（第%d次）", reason, tries)
    try:
        pause(0)
        dev.key_back()
        return True
    except device.DeviceError as exc:
        log.warning("按返回键失败：%s", exc)
        return False


def install_sigterm_as_interrupt():
    """把 SIGTERM 转成 KeyboardInterrupt，保证 `kill <pid>` 也走 finally 恢复设备。"""
    def _handler(signum, frame):
        raise KeyboardInterrupt
    try:
        signal.signal(signal.SIGTERM, _handler)
    except (ValueError, OSError):
        pass  # 非主线程等场景


pause = time.sleep

def wait_for_popup(dev, timeout=POPUP_WAIT):
    """点「领取成功」后轮询等待弹窗；返回 (是否出现, 最后一张截图)。"""
    deadline = time.monotonic() + timeout
    img = None
    while time.monotonic() < deadline:
        pause(0.6)
        try:
            img = dev.shot()
        except device.DeviceError:
            continue
        if find_reward(img):
            return True, img
    return False, img


def main(stop=None):
    ap = argparse.ArgumentParser()
    ap.add_argument("--max", type=int, default=0,
                    help="最多执行多少次点击后退出（0=无限）")
    ap.add_argument("--clean", action="store_true",
                    help="清空 screens/ 和 logs/ 下的截图后退出")
    ap.add_argument("--backend", choices=("auto", "adb", "wda"), default="auto",
                    help="设备后端：auto=自动探测(默认)，adb=Android，wda=iOS(WDA)")
    ap.add_argument("--wda-url", default=device.WdaDevice.DEFAULT_URL,
                    help="WDA 服务地址（默认 %(default)s）")
    ap.add_argument("--bundle-id", default=None,
                    help="iOS 目标 App 的 bundle id，用于卡住时重新拉起 App")
    args = ap.parse_args()
    global pause
    pause = time.sleep
    if stop is not None:
        def pause(delay):
            if stop.wait(delay):
                raise KeyboardInterrupt

    setup_logging()

    if args.clean:
        log.info("已清理 %d 个截图文件", clean_all())
        return

    dev = pick_backend(args)
    if dev is None:
        sys.exit(1)

    if dev.name == "adb":
        device.serial = dev.target_serial
    _trim(SCREEN_DIR, STUCK_KEEP)
    try:
        probe = dev.shot()
    except device.DeviceError as exc:
        log.error("无法获取手机截图：%s", exc)
        log.error("请确认手机已连接/授权（iOS 需 WDA 正常运行），然后重试。")
        sys.exit(1)
    width, height, orientation = screen_info(probe)
    log.info("后端=%s 设备截图尺寸=%dx%d，方向=%s，模板基准缩放=%.3f",
             dev.name, width, height, orientation, width / 1080.0)
    if height <= width:
        log.error("启动时检测到横屏（%dx%d）；为避免误点，请将手机切换到竖屏后重试。",
                  width, height)
        sys.exit(1)
    try:
        dev.keep_screen_on()
    except device.DeviceError as exc:
        log.warning("设置亮屏失败：%s", exc)
    if dev.name == "wda":
        log.info("iOS 后端：请确保手机已解锁，且 "
                 "「设置→显示与亮度→自动锁定」设为「永不」，否则屏幕会锁")
    log.info("启动，开始循环（Ctrl+C 停止）")

    tap_failures = 0
    actions = 0
    cycle = 0
    shot_fail_streak = 0
    landscape_warned = False
    guard = CountdownGuard()
    claimed_cooldown_until = 0.0  # 点「领取成功」未见弹窗后的冷却截止时间
    claim_seen_since = None       # 「领取成功」连续可见的起始时间（防误判卡死）
    countdown_logged = False
    idle_since = None             # 连续无匹配的起始时间（None=不在空等状态）
    last_stuck_shot = 0.0
    last_idle_back = 0.0
    back_tries = 0
    idle_info_logged = False
    escape_tries = 0              # 「无新视频」/失效页面的退出尝试次数
    last_escape_tap = float("-inf")
    nopopup_streak = 0            # 连续点「领取成功」未见弹窗的次数
    install_sigterm_as_interrupt()
    try:
        while True:
            pause(0)
            try:
                img = dev.shot()
            except device.DeviceError as exc:
                shot_fail_streak += 1
                guard.reset()
                idle_since = claim_seen_since = None
                if shot_fail_streak >= 6:
                    log.error("连续 6 轮截图失败，已停止。请检查授权和连接后重启任务：%s", exc)
                    return False
                delay = min(2 ** (shot_fail_streak - 1), 15)
                log.warning("截图失败 %d/6，%d 秒后重试：%s", shot_fail_streak, delay, exc)
                pause(delay)
                continue
            if shot_fail_streak:
                log.info("设备已恢复（此前截图连续失败 %d 次）", shot_fail_streak)
                shot_fail_streak = 0

            width, height, _ = screen_info(img)
            if height <= width:
                guard.reset()
                idle_since = claim_seen_since = None
                if not landscape_warned:
                    log.warning("检测到横屏 %dx%d，已暂停点击，等待恢复竖屏",
                                width, height)
                    landscape_warned = True
                pause(2.0)
                continue
            if landscape_warned:
                log.info("已恢复竖屏 %dx%d，继续识别", width, height)
                landscape_warned = False

            pause(0)
            hit = find_reward(img)
            if hit:
                tpl, box = hit
                idle_since = None
                back_tries = 0
                idle_info_logged = False
                escape_tries = 0
                nopopup_streak = 0
                x, y = vision.center(box)
                save_shot(img, "reward")
                if not safe_tap(dev, x, y):
                    tap_failures += 1
                    if tap_failures >= 3:
                        log.error("连续点击失败 3 次，停止任务")
                        return False
                    pause(2 ** tap_failures)
                    continue
                tap_failures = 0
                actions += 1
                cycle += 1
                guard.reset()
                claim_seen_since = None
                countdown_logged = False
                log.info("第%d轮 [领取奖励] %s score=%.3f 点击(%d,%d) "
                         "| 累计点击=%d", cycle, tpl, box[4], x, y, actions)
                pause(random.uniform(2.5, 4.0))
                if args.max and actions >= args.max:
                    log.info("达到 --max=%d，退出", args.max)
                    break
                continue

            box = find_claimed(img)
            if box:
                idle_since = None
                back_tries = 0
                idle_info_logged = False
                now = time.monotonic()
                if claim_seen_since is None:
                    claim_seen_since = now
                escape_reason = None
                if find_novideo_text(img) is not None:
                    escape_reason = "检测到「当前无新视频」"
                elif nopopup_streak >= NOPUPUP_ESCAPE_AFTER:
                    escape_reason = f"连续{nopopup_streak}次点「领取成功」均无弹窗"
                if escape_reason is not None:
                    # 视频源失效/页面卡死：点「领取成功」不会出弹窗，走退出逻辑
                    if now - last_escape_tap >= ESCAPE_TAP_EVERY:
                        if escape_tries >= 4:
                            log.error("退出页面失败，已停止，请检查手机")
                            return False
                        pause(0)
                        escape_tries += 1
                        last_escape_tap = now
                        save_shot(img, "novideo")
                        attempt_escape(dev, img, box, escape_tries, escape_reason)
                    pause(2.0)
                    continue
                escape_tries = 0
                if now < claimed_cooldown_until:
                    # 刚点过「领取成功」但没等到弹窗：冷却期内不重复点击，
                    # 若弹窗随后出现，上方 find_reward 分支仍会正常处理
                    pause(1.0)
                    continue
                ticking, decided = guard.is_ticking(img, box)
                if not decided:
                    # 首帧/画面切换：先采基线，下一帧再判定（仅一次约1.5s）
                    pause(COUNTDOWN_BASELINE_DELAY)
                    continue
                if (ticking and now - claim_seen_since < CLAIM_MAX_WAIT):
                    # 倒计时数字仍在跳动，此时按钮未生效，点了会触发提前退出弹窗
                    if not countdown_logged:
                        log.info("广告倒计时未结束，等待「领取成功」可点击")
                        countdown_logged = True
                    pause(1.5)
                    continue
                if ticking:
                    log.error("倒计时区域持续变化超过 %.0fs，停止以避免误点", CLAIM_MAX_WAIT)
                    return False
                countdown_logged = False
                claim_seen_since = None
                x, y = vision.center(box)
                save_shot(img, "claimed")
                if not safe_tap(dev, x, y):
                    tap_failures += 1
                    if tap_failures >= 3:
                        log.error("连续点击失败 3 次，停止任务")
                        return False
                    pause(2 ** tap_failures)
                    continue
                tap_failures = 0
                actions += 1
                log.info("[领取成功] score=%.3f 点击(%d,%d) | 累计点击=%d",
                         box[4], x, y, actions)
                ok, img2 = wait_for_popup(dev)
                if not ok:
                    claimed_cooldown_until = time.monotonic() + CLAIMED_COOLDOWN
                    nopopup_streak += 1
                    if img2 is not None:
                        note = f"已存图: {os.path.basename(save_shot(img2, 'nopopup'))}"
                    else:
                        note = "（期间始终无法截图，未存图）"
                    log.warning("点「领取成功」后 %.0fs 内未见弹窗，"
                                "可能进入了落地页/直播间，%s；%.0fs 内不再重复点击",
                                POPUP_WAIT, note, CLAIMED_COOLDOWN)
                else:
                    nopopup_streak = 0
                if args.max and actions >= args.max:
                    log.info("达到 --max=%d，退出", args.max)
                    break
                continue

            guard.reset()
            claim_seen_since = None
            countdown_logged = False
            escape_tries = 0
            nopopup_streak = 0
            now = time.monotonic()
            if idle_since is None:  # 进入新的空等阶段
                idle_since = now
                last_stuck_shot = now
                last_idle_back = 0.0
            idle_time = now - idle_since
            if idle_time >= 30 and not idle_info_logged:
                idle_info_logged = True
                log.info("已连续无匹配约 %ds，处于观看/过渡/直播间等状态",
                         int(idle_time))
            if (idle_time >= IDLE_BACK_AFTER
                    and now - last_idle_back >= IDLE_BACK_EVERY):
                if back_tries >= 2:
                    log.error("两次返回后仍未识别页面，已停止，请检查界面")
                    return False
                pause(0)
                back_tries += 1
                log.warning("连续无匹配约 %ds，疑似卡在直播间/落地页，"
                            "按返回键尝试退出（第%d次）", int(idle_time),
                            back_tries)
                try:
                    dev.key_back()
                except device.DeviceError as exc:
                    log.warning("退出落地页失败：%s", exc)
                last_idle_back = now
            if now - last_stuck_shot >= STUCK_SHOT_EVERY:
                p = save_stuck(img)
                log.warning("长时间无匹配，已存截图: %s", p or "(写入失败)")
                last_stuck_shot = now
            pause(2.0)
    except KeyboardInterrupt:
        log.info("已手动停止（本轮累计点击 %d 次）", actions)
    finally:
        dev.restore_screen()


if __name__ == "__main__":
    main()
