import os
import sys
import unittest

import cv2
import numpy as np


ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
if ROOT not in sys.path:
    sys.path.insert(0, ROOT)

import main
import vision


class AdaptiveMatchingTests(unittest.TestCase):
    SIZES = ((720, 1600), (1080, 2400), (1440, 3200))

    @staticmethod
    def make_screen(width, height, template_name, relative_roi):
        rng = np.random.default_rng(42)
        screen = rng.integers(0, 30, (height, width, 3), dtype=np.uint8)
        template = vision.load_tpl(template_name)
        scale = width / 1080.0
        tw = int(round(template.shape[1] * scale))
        th = int(round(template.shape[0] * scale))
        interpolation = cv2.INTER_AREA if scale < 1.0 else cv2.INTER_CUBIC
        template = cv2.resize(template, (tw, th), interpolation=interpolation)
        x0, y0, x1, y1 = vision.relative_roi(screen, relative_roi)
        x = x0 + max(1, (x1 - x0 - tw) // 2)
        y = y0 + max(1, (y1 - y0 - th) // 2)
        screen[y:y + th, x:x + tw] = template
        return screen, (x, y, tw, th)

    def test_reference_rois_preserve_original_coordinates(self):
        screen = np.zeros((2400, 1080, 3), dtype=np.uint8)
        self.assertEqual(
            vision.relative_roi(screen, main.ROI_CLAIMED_REL),
            (730, 60, 1080, 230),
        )
        self.assertEqual(
            vision.relative_roi(screen, main.ROI_REWARD_REL),
            (0, 800, 1080, 1900),
        )

    def test_claimed_template_at_multiple_resolutions(self):
        for width, height in self.SIZES:
            with self.subTest(size=(width, height)):
                screen, expected = self.make_screen(
                    width, height, "claimed_success.png", main.ROI_CLAIMED_REL
                )
                hit = main.find_claimed(screen)
                self.assertIsNotNone(hit)
                self.assertEqual(hit[:4], expected)
                self.assertGreaterEqual(hit[4], main.CLAIMED_THR)

    def test_reward_template_at_multiple_resolutions(self):
        for template_name in main.REWARD_TPLS:
            for width, height in self.SIZES:
                with self.subTest(template=template_name, size=(width, height)):
                    screen, expected = self.make_screen(
                        width, height, template_name, main.ROI_REWARD_REL
                    )
                    hit = main.find_reward(screen)
                    self.assertIsNotNone(hit)
                    self.assertEqual(hit[0], template_name)
                    self.assertEqual(hit[1][:4], expected)
                    self.assertGreaterEqual(hit[1][4], main.REWARD_THR)

    def test_android_reward_template_registered(self):
        # Android 弹窗样式与 iOS 不同：必须有独立模板，否则弹窗无法识别
        self.assertIn("reward_green_and.png", main.REWARD_TPLS)
        tpl = vision.load_tpl("reward_green_and.png")
        self.assertGreater(tpl.shape[0], 0)

    @staticmethod
    def claimed_screen(width, digit_x_offsets):
        """构造顶栏画面：claimed 模板 + 左侧若干灰色“数字”块。"""
        height = 2400
        screen = np.zeros((height, width, 3), dtype=np.uint8)
        template = vision.load_tpl("claimed_success.png")
        scale = width / 1080.0
        tw = int(round(template.shape[1] * scale))
        th = int(round(template.shape[0] * scale))
        template = cv2.resize(template, (tw, th))
        bx = width - int(0.13 * width) - tw
        by = int(128 * scale)
        screen[by:by + th, bx:bx + tw] = template
        for off in digit_x_offsets:
            dx = bx - int(tw * 1.2) + int(off * scale)
            screen[by:by + th, dx:dx + int(30 * scale)] = 90
        return screen, (bx, by, tw, th)

    def test_countdown_guard_detects_ticking_digits(self):
        width, height = 1080, 2400
        screen_a, box = self.claimed_screen(width, [0, 40])
        screen_b, _ = self.claimed_screen(width, [6, 46])  # 数字块位移模拟秒数跳动
        guard = main.CountdownGuard()
        ticking, decided = guard.is_ticking(screen_a, box)
        self.assertFalse(decided)  # 首帧只采基线
        ticking, decided = guard.is_ticking(screen_b, box)
        self.assertTrue(decided)
        self.assertTrue(ticking)   # 条带内容在变 => 倒计时在走

    def test_countdown_guard_static_means_claimable(self):
        width, height = 1080, 2400
        screen_a, box = self.claimed_screen(width, [])
        guard = main.CountdownGuard()
        guard.is_ticking(screen_a, box)
        ticking, decided = guard.is_ticking(screen_a, box)
        self.assertTrue(decided)
        self.assertFalse(ticking)  # 条带静止 => 可领取

    def test_countdown_guard_resets_on_position_shift(self):
        width, height = 1080, 2400
        screen_a, box = self.claimed_screen(width, [0, 40])
        screen_b, box_shifted = self.claimed_screen(width, [0, 40])
        # 人为平移命中框位置，模拟倒计时结束后的版式变化
        tpl = vision.load_tpl("claimed_success.png")
        th, tw = tpl.shape[:2]
        screen_b = np.zeros_like(screen_b)
        bx2, by2 = box_shifted[0] - 60, box_shifted[1]
        screen_b[by2:by2 + th, bx2:bx2 + tw] = tpl
        guard = main.CountdownGuard()
        guard.is_ticking(screen_a, box)
        ticking, decided = guard.is_ticking(screen_b, (bx2, by2, tw, th))
        self.assertFalse(decided)  # 位置漂移 => 重新采基线，不误判

    def test_novideo_text_detection(self):
        screen = np.zeros((2400, 1080, 3), dtype=np.uint8)
        tpl = vision.load_tpl("novideo_text.png")
        th, tw = tpl.shape[:2]
        screen[1176:1176 + th, 408:408 + tw] = tpl
        hit = main.find_novideo_text(screen)
        self.assertIsNotNone(hit)
        rng = np.random.default_rng(3)
        self.assertIsNone(
            main.find_novideo_text(rng.integers(0, 256, (2400, 1080, 3),
                                                dtype=np.uint8)))

    def test_novideo_close_position_filter(self):
        # 「当前无新视频」的×按钮必须位于广告条上方，广告条自带的×不算
        screen = np.zeros((2400, 1080, 3), dtype=np.uint8)
        tpl = vision.load_tpl("novideo_close.png")
        th, tw = tpl.shape[:2]
        screen[50:50 + th, 934:934 + tw] = tpl  # 广告条(claimed顶边y=128)上方
        hit = main.find_novideo_close(screen, (788, 128, 150, 48, 1.0))
        self.assertIsNotNone(hit)
        screen2 = np.zeros((2400, 1080, 3), dtype=np.uint8)
        screen2[130:130 + th, 934:934 + tw] = tpl  # 广告条高度上 => 应被过滤
        self.assertIsNone(
            main.find_novideo_close(screen2, (788, 128, 150, 48, 1.0)))

    def test_random_screen_does_not_match(self):
        rng = np.random.default_rng(7)
        screen = rng.integers(0, 256, (1600, 720, 3), dtype=np.uint8)
        self.assertIsNone(main.find_claimed(screen))
        self.assertIsNone(main.find_reward(screen))

    def test_landscape_is_reported(self):
        screen = np.zeros((1080, 2400, 3), dtype=np.uint8)
        self.assertEqual(main.screen_info(screen), (2400, 1080, "横屏"))

    def test_scaled_template_is_cached(self):
        a = vision.scaled_tpl("claimed_success.png", 100, 40)
        b = vision.scaled_tpl("claimed_success.png", 100, 40)
        self.assertIs(a, b)  # 命中缓存应返回同一对象


if __name__ == "__main__":
    unittest.main()
