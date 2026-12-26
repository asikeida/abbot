"""设备抽象层：Android(adb) 与 iOS(WebDriverAgent) 双后端。

两个后端实现同一套最小接口，供 main.py 使用：
    shot()            截屏，返回 BGR ndarray（失败重试，最终抛 DeviceError）
    tap(x, y)         按坐标点击
    key_back()        “返回”：Android 发返回键；iOS 重新拉起目标 App
    keep_screen_on()  启动时亮屏/保活
    restore_screen()  退出时恢复

iOS 后端依赖 WebDriverAgent(WDA)：
    1. 在 Mac 上用 Xcode 把 WDA 签名并安装到 iPhone（免费 Apple ID 证书 7 天有效）；
    2. Linux 上用 tidevice/go-ios 启动并转发端口，例如：
         tidevice xctest -B com.facebook.WebDriverAgentRunner.xctrunner
         tidevice wdaproxy 8100
    3. 之后 WDA 在 http://127.0.0.1:8100 提供 HTTP 接口。
"""

import base64
import os
serial = None
import json
import subprocess
import time
import urllib.error
import urllib.request

import cv2
import numpy as np


class DeviceError(RuntimeError):
    """设备不可用或操作失败。"""


class BaseDevice:
    name = "base"

    def shot(self):
        raise NotImplementedError

    def tap(self, x, y):
        raise NotImplementedError

    def key_back(self):
        raise NotImplementedError

    def keep_screen_on(self):
        pass

    def restore_screen(self):
        pass


class AdbDevice(BaseDevice):
    """Android 真机：adb 实现。"""

    name = "adb"

    @staticmethod
    def _adb(*args, binary=False):
        try:
            adb = os.path.join(os.path.dirname(__file__), "platform-tools", "adb.exe")
            if os.name != "nt" or not os.path.isfile(adb):
                adb = "adb"
            target = ["-s", serial] if serial and args[0] != "devices" else []
            r = subprocess.run([adb, *target, *args], capture_output=True,
                               timeout=15, creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
        except subprocess.TimeoutExpired as exc:
            raise DeviceError("ADB 超时，请检查 USB 连接") from exc
        except FileNotFoundError as exc:
            raise DeviceError(
                "未找到 adb 命令，请先安装 Android Platform Tools 并将其加入 PATH"
            ) from exc
        if r.returncode != 0 and not binary:
            raise DeviceError(r.stderr.decode("utf-8", "ignore"))
        return r.stdout

    @classmethod
    def list_devices(cls):
        """解析 `adb devices`，返回 [(serial, state)]。"""
        out = cls._adb("devices").decode("utf-8", "ignore")
        devices = []
        for line in out.splitlines()[1:]:
            parts = line.split()
            if len(parts) >= 2:
                devices.append((parts[0], parts[1]))
        return [d for d in devices if not serial or d[0] == serial]

    @classmethod
    def available(cls):
        try:
            return any(st == "device" for _, st in cls.list_devices())
        except DeviceError:
            return False

    def shot(self, retries=3, delay=1.0):
        """截屏；对临时掉线等失败自动重试。"""
        reason = "unknown"
        for attempt in range(1, retries + 1):
            try:
                data = self._adb("exec-out", "screencap", "-p", binary=True)
            except DeviceError as exc:
                reason = str(exc)
                if attempt < retries:
                    time.sleep(delay)
                continue
            if data:
                img = cv2.imdecode(np.frombuffer(data, np.uint8), cv2.IMREAD_COLOR)
                if img is not None:
                    return img
                reason = "failed to decode screenshot"
            else:
                reason = "empty screenshot (device offline?)"
            if attempt < retries:
                time.sleep(delay)
        raise DeviceError(f"failed to capture screenshot: {reason}")

    def tap(self, x, y):
        self._adb("shell", "input", "tap", str(int(x)), str(int(y)))

    def key_back(self):
        self._adb("shell", "input", "keyevent", "KEYCODE_BACK")

    def keep_screen_on(self):
        self._adb("shell", "input", "keyevent", "KEYCODE_WAKEUP")
        raw = self._adb("shell", "settings", "get", "global",
                        "stay_on_while_plugged_in").strip()
        if raw.isdigit():
            self._previous_power = raw.decode("ascii")
            self._adb("shell", "svc", "power", "stayon", "true")

    def restore_screen(self):
        try:
            if hasattr(self, "_previous_power"):
                self._adb("shell", "settings", "put", "global",
                          "stay_on_while_plugged_in", self._previous_power)
        except DeviceError:
            pass


class WdaDevice(BaseDevice):
    """iPhone 真机：WebDriverAgent 实现（需已安装并启动 WDA）。"""

    name = "wda"
    DEFAULT_URL = "http://127.0.0.1:8100"

    def __init__(self, base_url=DEFAULT_URL, bundle_id=None, timeout=10.0):
        self.base_url = base_url.rstrip("/")
        self.bundle_id = bundle_id
        self.timeout = timeout
        self.session_id = self._open_session()

    # ---------- HTTP 基础 ----------

    def _request(self, method, path, payload=None):
        data = None
        if payload is not None:
            data = json.dumps(payload).encode("utf-8")
        req = urllib.request.Request(self.base_url + path, data=data, method=method)
        if data is not None:
            req.add_header("Content-Type", "application/json")
        try:
            with urllib.request.urlopen(req, timeout=self.timeout) as resp:
                body = resp.read()
        except urllib.error.URLError as exc:
            raise DeviceError(
                f"无法连接 WDA({self.base_url})：{getattr(exc, 'reason', exc)}"
            ) from exc
        except OSError as exc:  # timeout 等
            raise DeviceError(f"WDA 请求超时/失败({self.base_url})：{exc}") from exc
        if not body:
            return None
        try:
            return json.loads(body.decode("utf-8"))
        except ValueError:
            return None

    def _open_session(self):
        r = self._request("POST", "/session", {"capabilities": {}})
        sid = (r or {}).get("sessionId")
        if not sid:
            raise DeviceError(
                "WDA 创建会话失败，请确认 WDA 已在 iPhone 上正常运行"
            )
        return sid

    @classmethod
    def available(cls, base_url=DEFAULT_URL, timeout=2.0):
        url = base_url.rstrip("/") + "/status"
        try:
            with urllib.request.urlopen(url, timeout=timeout) as resp:
                return resp.status == 200
        except Exception:
            return False

    # ---------- 设备接口 ----------

    def shot(self, retries=3, delay=1.0):
        """GET /screenshot 返回 JSON，value 为 base64 PNG。"""
        reason = "unknown"
        for attempt in range(1, retries + 1):
            try:
                r = self._request("GET", "/screenshot")
            except DeviceError as exc:
                r = None
                reason = str(exc)
            value = (r or {}).get("value")
            img = None
            if value:
                try:
                    raw = base64.b64decode(value)
                    img = cv2.imdecode(np.frombuffer(raw, np.uint8),
                                       cv2.IMREAD_COLOR)
                except Exception:
                    img = None
            if img is not None:
                return img
            if value:
                reason = "failed to decode screenshot"
            elif r is not None:
                reason = "empty screenshot (WDA session invalid?)"
            if attempt < retries:
                time.sleep(delay)
        raise DeviceError(f"failed to capture screenshot: {reason}")

    @staticmethod
    def tap_payload(x, y):
        """构造 W3C actions 坐标点击请求体。"""
        return {
            "actions": [{
                "type": "pointer",
                "id": "finger1",
                "parameters": {"pointerType": "touch"},
                "actions": [
                    {"type": "pointerMove", "duration": 0,
                     "x": int(x), "y": int(y)},
                    {"type": "pointerDown", "button": 0},
                    {"type": "pause", "duration": 60},
                    {"type": "pointerUp", "button": 0},
                ],
            }]
        }

    def tap(self, x, y):
        path = f"/session/{self.session_id}/actions"
        r = self._request("POST", path, self.tap_payload(x, y))
        # WDA 出错时返回非零 status 字段
        if isinstance(r, dict) and r.get("status") not in (None, 0):
            raise DeviceError(f"WDA 点击失败 status={r.get('status')}")

    def launch_app(self):
        if not self.bundle_id:
            raise DeviceError("未指定 --bundle-id，无法拉起目标 App")
        path = f"/session/{self.session_id}/wda/apps/launch"
        self._request("POST", path, {"bundleId": self.bundle_id})

    def key_back(self):
        """iOS 没有系统返回键：用「重新拉起目标 App」代替退出落地页。"""
        self.launch_app()

    def keep_screen_on(self):
        """iOS 无 stayon 等价物；把目标 App 拉到前台并提示用户改自动锁定。"""
        if self.bundle_id:
            try:
                self.launch_app()
            except DeviceError:
                pass


def open_device(backend="auto", wda_url=WdaDevice.DEFAULT_URL, bundle_id=None):
    """按名称或自动探测创建设备后端；失败抛 DeviceError。"""
    if backend == "adb":
        return AdbDevice()
    if backend == "wda":
        return WdaDevice(base_url=wda_url, bundle_id=bundle_id)
    if backend == "auto":
        if AdbDevice.available():
            return AdbDevice()
        if WdaDevice.available(wda_url):
            return WdaDevice(base_url=wda_url, bundle_id=bundle_id)
        raise DeviceError(
            f"自动探测失败：未发现 adb 设备，WDA({wda_url}) 也不可达"
        )
    raise DeviceError(f"未知后端: {backend}（可选 auto/adb/wda）")
