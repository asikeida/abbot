import unittest
from unittest import mock

import device
import main

DEFAULT_WDA_URL = device.WdaDevice.DEFAULT_URL


class FakeArgs:
    def __init__(self, backend="auto", bundle_id="com.example.app"):
        self.backend = backend
        self.wda_url = DEFAULT_WDA_URL
        self.bundle_id = bundle_id


class TapPayloadTests(unittest.TestCase):
    def test_payload_structure(self):
        p = device.WdaDevice.tap_payload(540, 1282)
        self.assertEqual(p["actions"][0]["parameters"],
                         {"pointerType": "touch"})
        acts = p["actions"][0]["actions"]
        self.assertEqual(acts[0]["x"], 540)
        self.assertEqual(acts[0]["y"], 1282)
        self.assertEqual([a["type"] for a in acts],
                         ["pointerMove", "pointerDown", "pause", "pointerUp"])


class OpenDeviceTests(unittest.TestCase):
    def test_unknown_backend_raises(self):
        with self.assertRaises(device.DeviceError):
            device.open_device("xxx")


class WdaAvailableTests(unittest.TestCase):
    def test_unreachable_url_is_false(self):
        # 127.0.0.1:1 无服务，立刻拒绝，不依赖外部网络
        self.assertFalse(
            device.WdaDevice.available("http://127.0.0.1:1", timeout=0.5))


class _StubWda:
    name = "wda"

    def __init__(self, base_url=None, bundle_id=None, timeout=10.0):
        self.base_url = base_url
        self.bundle_id = bundle_id

    @staticmethod
    def available(url, timeout=2.0):
        return True


class BackendSelectionTests(unittest.TestCase):
    def test_auto_prefers_adb(self):
        with mock.patch.object(device.AdbDevice, "list_devices",
                               return_value=[("SERIAL", "device")]):
            dev = main.pick_backend(FakeArgs("auto"))
        self.assertEqual(dev.name, "adb")

    def test_auto_falls_back_to_wda(self):
        with mock.patch.object(device.AdbDevice, "list_devices",
                               return_value=[]), \
             mock.patch.object(device, "WdaDevice", _StubWda):
            dev = main.pick_backend(FakeArgs("auto"))
        self.assertEqual(dev.name, "wda")

    def test_auto_without_any_backend_returns_none(self):
        class _DeadWda(_StubWda):
            @staticmethod
            def available(url, timeout=2.0):
                return False
        with mock.patch.object(device.AdbDevice, "list_devices",
                               return_value=[]), \
             mock.patch.object(device, "WdaDevice", _DeadWda):
            self.assertIsNone(main.pick_backend(FakeArgs("auto")))

    def test_wda_without_bundle_id_still_works(self):
        with mock.patch.object(device, "WdaDevice", _StubWda):
            dev = main.pick_backend(FakeArgs("wda", bundle_id=None))
        self.assertEqual(dev.name, "wda")

    def test_adb_unauthorized_returns_none(self):
        with mock.patch.object(device.AdbDevice, "list_devices",
                               return_value=[("SERIAL", "unauthorized")]):
            self.assertIsNone(main.pick_backend(FakeArgs("adb")))


class WdaGuardTests(unittest.TestCase):
    def test_launch_app_requires_bundle_id(self):
        w = _StubWda.__new__(_StubWda)  # 不走网络
        w.bundle_id = None
        with self.assertRaises(device.DeviceError):
            device.WdaDevice.launch_app(w)


class MiscTests(unittest.TestCase):
    def test_setup_logging_idempotent(self):
        main.setup_logging()
        n = len(main.log.handlers)
        main.setup_logging()
        self.assertEqual(len(main.log.handlers), n)


if __name__ == "__main__":
    unittest.main()
