"""手动截屏小工具：python capture.py [输出路径]（Android，复用 device 层重试）。"""

import os
import sys

import cv2

import device


def capture(out_path):
    img = device.AdbDevice().shot()
    out_dir = os.path.dirname(os.path.abspath(out_path))
    os.makedirs(out_dir, exist_ok=True)
    if not cv2.imwrite(out_path, img):
        raise RuntimeError(f"failed to write: {out_path}")
    return out_path


if __name__ == "__main__":
    out = sys.argv[1] if len(sys.argv) > 1 else os.path.join(
        os.path.dirname(__file__), "screens", "shot.png")
    try:
        capture(out)
    except device.DeviceError as exc:
        sys.exit(f"截屏失败：{exc}\n请确认手机已连接并授权后重试。")
    print("saved:", out)
