"""模板匹配工具（与设备无关）。

设备相关的截屏/点击已拆到 device.py。
"""

import os

import cv2
import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
TPL_DIR = os.path.join(HERE, "templates")

_tpl_cache = {}
_scaled_cache = {}
_last_hit_size = {}  # 模板名 -> (tw, th)，用于命中帧优先尝试上次命中的尺度


def relative_roi(img, bounds):
    """Convert fractional (x0, y0, x1, y1) bounds to clipped pixels."""
    h, w = img.shape[:2]
    x0, y0, x1, y1 = bounds
    return (
        max(0, min(w, int(round(x0 * w)))),
        max(0, min(h, int(round(y0 * h)))),
        max(0, min(w, int(round(x1 * w)))),
        max(0, min(h, int(round(y1 * h)))),
    )


def scale_candidates(img, reference_width=1080):
    """Return template scales around the screen-width-derived base scale."""
    base = img.shape[1] / float(reference_width)
    return tuple(base * factor for factor in (1.0, 0.925, 1.075, 0.85, 1.15, 0.775, 1.225, 0.70, 1.30))


def load_tpl(name):
    if name not in _tpl_cache:
        p = os.path.join(TPL_DIR, name)
        tpl = cv2.imdecode(np.fromfile(p, dtype=np.uint8), cv2.IMREAD_COLOR)
        if tpl is None:
            raise FileNotFoundError(f"failed to load template: {p}")
        _tpl_cache[name] = tpl
    return _tpl_cache[name]


def scaled_tpl(name, tw, th):
    """按目标尺寸取缩放后的模板；同尺寸结果缓存，避免每帧重复 resize。"""
    key = (name, tw, th)
    cached = _scaled_cache.get(key)
    if cached is not None:
        return cached
    tpl = load_tpl(name)
    interpolation = cv2.INTER_AREA if tw < tpl.shape[1] else cv2.INTER_CUBIC
    cached = cv2.resize(tpl, (tw, th), interpolation=interpolation)
    if len(_scaled_cache) > 64:  # 防御异常尺寸撑爆缓存
        _scaled_cache.clear()
    _scaled_cache[key] = cached
    return cached


def find(name, img, roi=None, thr=0.80, scales=None, pick_best=False):
    tpl = load_tpl(name)
    x0, y0, x1, y1 = (0, 0, img.shape[1], img.shape[0]) if roi is None else roi
    sub = img[y0:y1, x0:x1]
    scale_list = list(scales or (1.0,))
    last = _last_hit_size.get(name)
    if last is not None and not pick_best:
        # 同一设备上命中尺度几乎不变：优先尝试上次命中的尺度，命中即返回
        base_w = tpl.shape[1]
        scale_list.sort(key=lambda s: abs(int(round(base_w * s)) - last[0]))
    best = None
    for scale in scale_list:
        if scale <= 0:
            continue
        tw = max(1, int(round(tpl.shape[1] * scale)))
        th = max(1, int(round(tpl.shape[0] * scale)))
        if sub.shape[0] < th or sub.shape[1] < tw:
            continue
        candidate = scaled_tpl(name, tw, th)
        res = cv2.matchTemplate(sub, candidate, cv2.TM_CCOEFF_NORMED)
        _, maxv, _, maxloc = cv2.minMaxLoc(res)
        if maxv >= thr:
            if not pick_best:
                _last_hit_size[name] = (tw, th)
                return (maxloc[0] + x0, maxloc[1] + y0, tw, th, float(maxv))
            if best is None or maxv > best[4]:
                best = (maxloc[0] + x0, maxloc[1] + y0, tw, th, float(maxv))
    if best is not None:
        _last_hit_size[name] = (best[2], best[3])
    return best


def center(box):
    x, y, w, h = box[:4]
    return x + w // 2, y + h // 2
