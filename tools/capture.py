"""Capture a top-level window on Windows to PNG using GDI BitBlt + Pillow.

Usage: python tools/capture.py <output.png> [title] [--print] [--delay 0.8]
Used only for local GUI verification.
"""
import ctypes
import sys
import time
from ctypes import wintypes

from PIL import Image

user32 = ctypes.windll.user32
gdi32 = ctypes.windll.gdi32
user32.SetProcessDPIAware()

SRCCOPY = 0x00CC0020
DIB_RGB_COLORS = 0


class BITMAPINFOHEADER(ctypes.Structure):
    _fields_ = [
        ("biSize", wintypes.DWORD),
        ("biWidth", wintypes.LONG),
        ("biHeight", wintypes.LONG),
        ("biPlanes", wintypes.WORD),
        ("biBitCount", wintypes.WORD),
        ("biCompression", wintypes.DWORD),
        ("biSizeImage", wintypes.DWORD),
        ("biXPelsPerMeter", wintypes.LONG),
        ("biYPelsPerMeter", wintypes.LONG),
        ("biClrUsed", wintypes.DWORD),
        ("biClrImportant", wintypes.DWORD),
    ]


def find_window(title_part: str) -> int:
    exact = user32.FindWindowW(None, title_part)
    if exact:
        return exact
    found = []
    proc_type = ctypes.WINFUNCTYPE(ctypes.c_bool, wintypes.HWND, wintypes.LPARAM)

    def callback(hwnd, _lparam):
        length = user32.GetWindowTextLengthW(hwnd)
        buf = ctypes.create_unicode_buffer(length + 1)
        user32.GetWindowTextW(hwnd, buf, length + 1)
        if title_part.lower() in buf.value.lower() and user32.IsWindowVisible(hwnd):
            found.append((hwnd, buf.value))
        return True

    user32.EnumWindows(proc_type(callback), 0)
    return found[0][0] if found else 0


def capture(hwnd: int, use_print: bool = True) -> Image.Image:
    rect = wintypes.RECT()
    user32.GetWindowRect(hwnd, ctypes.byref(rect))
    width, height = rect.right - rect.left, rect.bottom - rect.top
    src_dc = user32.GetDC(0 if not use_print else hwnd)
    if not use_print:
        src_dc = user32.GetDC(0)
    mem_dc = gdi32.CreateCompatibleDC(src_dc)
    bmi = BITMAPINFOHEADER()
    bmi.biSize = ctypes.sizeof(BITMAPINFOHEADER)
    bmi.biWidth = width
    bmi.biHeight = -height
    bmi.biPlanes = 1
    bmi.biBitCount = 32
    bmi.biCompression = 0
    bits = ctypes.c_void_p()
    gdi32.CreateDIBSection.restype = ctypes.c_void_p
    gdi32.CreateDIBSection.argtypes = [
        wintypes.HDC, ctypes.c_void_p, wintypes.UINT, ctypes.POINTER(ctypes.c_void_p), ctypes.c_void_p, wintypes.DWORD,
    ]
    bmp = gdi32.CreateDIBSection(src_dc, ctypes.byref(bmi), DIB_RGB_COLORS, ctypes.byref(bits), None, 0)
    old = gdi32.SelectObject(mem_dc, ctypes.c_void_p(bmp))
    if use_print:
        ok = user32.PrintWindow(hwnd, mem_dc, 2)
    else:
        ok = gdi32.BitBlt(mem_dc, 0, 0, width, height, src_dc, rect.left, rect.top, SRCCOPY)
    if not ok:
        raise RuntimeError("capture call failed")
    buffer = ctypes.string_at(bits, width * height * 4)
    image = Image.frombuffer("RGB", (width, height), buffer, "raw", "BGRX", 0, 1).copy()
    gdi32.SelectObject(mem_dc, ctypes.c_void_p(old))
    gdi32.DeleteObject(ctypes.c_void_p(bmp))
    gdi32.DeleteDC(mem_dc)
    if not use_print:
        user32.ReleaseDC(0, src_dc)
    else:
        user32.ReleaseDC(hwnd, src_dc)
    return image


def main() -> None:
    output = sys.argv[1]
    title = "文件哨兵 FilePulse"
    use_print = True
    delay = 0.8
    args = sys.argv[2:]
    i = 0
    while i < len(args):
        if args[i] == "--delay":
            delay = float(args[i + 1])
            i += 2
        elif args[i] == "--screen":
            use_print = False
            i += 1
        else:
            title = args[i]
            i += 1
    hwnd = find_window(title)
    if not hwnd:
        raise SystemExit(f"window not found: {title}")
    if not use_print:
        user32.ShowWindow(hwnd, 9)
        user32.SetForegroundWindow(hwnd)
    time.sleep(delay)
    image = capture(hwnd, use_print=use_print)
    image.save(output)
    print(f"saved {output} {image.size} from hwnd={hwnd}")


if __name__ == "__main__":
    main()
