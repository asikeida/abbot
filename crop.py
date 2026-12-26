import sys
import cv2


def crop(src, dst, x, y, w, h):
    img = cv2.imread(src)
    c = img[y:y + h, x:x + w]
    cv2.imwrite(dst, c)
    print(f"cropped {c.shape[1]}x{c.shape[0]} -> {dst}")


if __name__ == "__main__":
    src, dst = sys.argv[1], sys.argv[2]
    x, y, w, h = (int(v) for v in sys.argv[3:7])
    crop(src, dst, x, y, w, h)
