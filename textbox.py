import sys
import cv2
import numpy as np


def bbox(path, x0, y0, x1, y1, thresh=180):
    img = cv2.imread(path, cv2.IMREAD_GRAYSCALE)
    roi = img[y0:y1, x0:x1]
    mask = (roi >= thresh).astype(np.uint8) * 255
    cnts, _ = cv2.findContours(mask, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_SIMPLE)
    if not cnts:
        print("no bright pixels")
        return
    xs, ys, xe, ye = 10**9, 10**9, -1, -1
    for c in cnts:
        x, y, w, h = cv2.boundingRect(c)
        xs, ys = min(xs, x), min(ys, y)
        xe, ye = max(xe, x + w), max(ye, y + h)
    print(f"roi=({x0},{y0},{x1},{y1}) bright bbox in image = "
          f"({xs + x0},{ys + y0},{xe - xs},{ye - ys})")


if __name__ == "__main__":
    p = sys.argv[1]
    a = [int(v) for v in sys.argv[2:6]]
    bbox(p, *a)
