import unittest
from unittest.mock import patch, call
import cv2
import numpy as np
import main, device, vision

class Portability(unittest.TestCase):
    def test_insets_and_display_scale(self):
        tpl = vision.load_tpl("claimed_success.png")
        for width, height, factor in [(720,1280,1.30),(1080,2520,0.70),(1440,2880,1.225)]:
            with self.subTest(width=width):
                scale = width / 1080 * factor
                img = np.zeros((height,width,3),np.uint8)
                w,h = [round(v*scale) for v in tpl.shape[:2][::-1]]
                x,y = int(width*.73),int(height*.105)
                img[y:y+h,x:x+w] = cv2.resize(tpl,(w,h),interpolation=cv2.INTER_AREA if scale<1 else cv2.INTER_CUBIC)
                self.assertEqual(main.find_claimed(img)[:4],(x,y,w,h))

    def test_timeout_recovers(self):
        dev = device.AdbDevice()
        png = cv2.imencode(".png",np.zeros((4,4,3),np.uint8))[1].tobytes()
        with patch.object(dev,"_adb",side_effect=[device.DeviceError("timeout"),png]):
            self.assertEqual(dev.shot(delay=0).shape,(4,4,3))

    def test_restore_original(self):
        dev = device.AdbDevice()
        with patch.object(dev,"_adb",side_effect=[b"",b"3\n",b"",b""]) as adb:
            dev.keep_screen_on()
            dev.restore_screen()
            self.assertEqual(adb.call_args,call("shell","settings","put","global","stay_on_while_plugged_in","3"))

    def test_failure_limits(self):
        from unittest.mock import Mock
        for failure in ("shot","tap"):
            with self.subTest(failure=failure):
                dev = Mock()
                dev.name = "adb"
                screen = np.zeros((200,100,3),np.uint8)
                dev.shot.side_effect = [screen]+([device.DeviceError("offline")]*6 if failure=="shot" else [screen]*3)
                dev.tap.side_effect = device.DeviceError("offline")
                stop = Mock()
                stop.wait.return_value = False
                try:
                    with patch("sys.argv",["main.py"]), patch.object(main,"pick_backend",return_value=dev), patch.object(main,"find_reward",return_value=("green",(1,2,3,4,1))), patch.object(main,"save_shot"):
                        self.assertIs(main.main(stop),False)
                        self.assertEqual(dev.tap.call_count,0 if failure=="shot" else 3)
                        dev.restore_screen.assert_called_once()
                        if failure=="shot":
                            self.assertEqual([c.args[0] for c in stop.wait.call_args_list if c.args[0]],[1,2,4,8,15])
                finally:
                    main.pause = main.time.sleep
                    device.serial = None
