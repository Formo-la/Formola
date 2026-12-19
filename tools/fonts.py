"""Fetch the Mac interface fonts from the pinned Google Fonts revision and verify them.

Usage: python3 tools/fonts.py. The files are build inputs, never tracked or fetched at runtime.
See docs/genesis/research/interfaces.md (SUR-04) for the pin, licenses and sizes.
"""
import hashlib
from pathlib import Path
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
TARGET = ROOT / "apps/mac/Sources/FormolaInterface/Fonts"
BASE = "https://raw.githubusercontent.com/google/fonts/ff5f6bca9517e1875f133deba6cc680c1212a936/ofl/"
FONTS = {
    "Inter.ttf": ("inter/Inter%5Bopsz,wght%5D.ttf", 876576, "29160a80ff49ddcab2c97711247e08b1fab27a484a329ce8b813d820dc559031"),
    "GeistMono.ttf": ("geistmono/GeistMono%5Bwght%5D.ttf", 171948, "d00e590b8eb3a59acc329b2d044fd143ae935090b7da33199ebee27cc7de8196"),
    "InstrumentSerif.ttf": ("instrumentserif/InstrumentSerif-Regular.ttf", 70012, "498efd461f6ddfcb7a111bf9a565709d2085d48201d501ead960d93e84ffbb88"),
}


def verified(path, size, digest):
    if not path.is_file():
        return False
    data = path.read_bytes()
    return len(data) == size and hashlib.sha256(data).hexdigest() == digest


def main():
    TARGET.mkdir(parents=True, exist_ok=True)
    for name, (source, size, digest) in FONTS.items():
        path = TARGET / name
        if verified(path, size, digest):
            continue
        with urllib.request.urlopen(BASE + source, timeout=60) as response:
            data = response.read()
        if len(data) != size or hashlib.sha256(data).hexdigest() != digest:
            raise SystemExit(f"{name} does not match the pinned font")
        partial = path.with_suffix(".part")
        partial.write_bytes(data)
        partial.replace(path)
    print("fonts verified")


if __name__ == "__main__":
    main()
