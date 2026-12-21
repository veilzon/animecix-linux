#!/usr/bin/env python3
"""VERSION dosyasındaki dört parçalı sürümü docs/ site dosyalarına uygular."""

from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parent.parent
VERSION_FILE = ROOT / "VERSION"
TARGETS = [ROOT / "docs/index.html", ROOT / "docs/en.html"]
VERSION_RE = re.compile(r"(?<![\d.])\d+\.\d+\.\d+\.\d+(?![\d.])")


def main() -> int:
    version = VERSION_FILE.read_text(encoding="utf-8").strip()
    if not re.fullmatch(r"\d+\.\d+\.\d+\.\d+", version):
        print(f"geçersiz sürüm: {version!r}", file=sys.stderr)
        return 1

    changed = []
    for path in TARGETS:
        old = path.read_text(encoding="utf-8")
        new = VERSION_RE.sub(version, old)
        if new != old:
            path.write_text(new, encoding="utf-8")
            changed.append(str(path.relative_to(ROOT)))

    print(f"site sürümü: {version}")
    if changed:
        print("güncellenen: " + ", ".join(changed))
    else:
        print("değişiklik yok")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
