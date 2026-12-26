import sys
import cv2
import numpy as np

RANGES = {
    "red": [
        (np.array([0, 120, 120]), np.array([8, 255, 255])),
        (np.array([172, 120, 120]), np.array([180, 255, 255])),
    ],
    "green": [
        (np.array([45, 120, 120]), np.array([85, 255, 255])),
    ],
}


def find(path, color, min_area=3000):
    img = cv2.imread(path)
    hsv = cv2.cvtColor(img, cv2.COLOR_BGR2HSV)
    mask = np.zeros(hsv.shape[:2], np.uint8)
    for lo, hi in RANGES[color]:
        mask |= cv2.inRange(hsv, lo, hi)
    k = np.ones((9, 9), np.uint8)
    mask = cv2.morphologyEx(mask, cv2.MORPH_CLOSE, k)
    mask = cv2.morphologyEx(mask, cv2.MORPH_OPEN, k)
    cnts, _ = cv2.findContours(mask, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_SIMPLE)
    out = []
    for c in cnts:
        a = cv2.contourArea(c)
        if a < min_area:
            continue
        x, y, w, h = cv2.boundingRect(c)
        out.append((int(a), x, y, w, h))
    out.sort(reverse=True)
    return img, out


if __name__ == "__main__":
    path = sys.argv[1]
    color = sys.argv[2] if len(sys.argv) > 2 else "red"
    img, res = find(path, color)
    print("image:", img.shape[1], "x", img.shape[0])
    for a, x, y, w, h in res:
        print(f"area={a} box=({x},{y},{w},{h}) center=({x + w // 2},{y + h // 2})")
