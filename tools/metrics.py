#!/usr/bin/env python3
"""产物预算与构建来源记录（替代 tools/metrics.mjs，零 Node/Bun 依赖）。

指标与限值沿用原 Node 版本：
  public_mb / html_mb / en_p95_kb / other_p95_kb / max_html_kb /
  fonts_css_gzip_kb / css_gzip_kb / js_gzip_kb / mathjax_gzip_kb /
  mathjax_fonts_gzip_kb / sre_worker_gzip_kb。
超限即退出 1；成功写 `public/metrics.json` 供部署后审计。

用法：python3 tools/metrics.py [--public public] [--theme themes/zola-sep]
"""

from __future__ import annotations

import gzip
import json
import sys
from pathlib import Path

LIMITS = {
    "public_mb": 900,
    "html_mb": 520,
    "en_p95_kb": 420,
    "other_p95_kb": 60,
    "max_html_kb": 2500,
    "fonts_css_gzip_kb": 60,
    "css_gzip_kb": 90,
    "js_gzip_kb": 30,
    "mathjax_gzip_kb": 700,
    "mathjax_fonts_gzip_kb": 3600,
    "sre_worker_gzip_kb": 220,
}


def walk(root: Path) -> list[Path]:
    files: list[Path] = []
    for entry in sorted(root.iterdir()):
        if entry.is_symlink():
            raise SystemExit(f"产物含符号链接: {entry}")
        if entry.is_dir():
            files.extend(walk(entry))
        else:
            files.append(entry)
    return files


def kb(size: int) -> float:
    return round(size / 1024, 1)


def mb(size: int) -> float:
    return round(size / 1048576, 1)


def gzip_size(path: Path) -> int:
    return len(gzip.compress(path.read_bytes(), 9))


def percentile(values: list[int], ratio: float) -> int:
    if not values:
        return 0
    values = sorted(values)
    index = min(len(values) - 1, int(len(values) * ratio))
    return values[index]


def main(argv: list[str]) -> int:
    public = Path("public")
    theme = Path("themes/zola-sep")
    index = 0
    while index < len(argv):
        if argv[index] == "--public":
            public = Path(argv[index + 1])
            index += 2
        elif argv[index] == "--theme":
            theme = Path(argv[index + 1])
            index += 2
        else:
            print(f"未知参数: {argv[index]}", file=sys.stderr)
            return 2
    if not public.is_dir():
        print(f"缺少产物目录: {public}", file=sys.stderr)
        return 2

    files = walk(public)
    html = [p for p in files if p.suffix == ".html"]
    if not html:
        print("没有 HTML 产物", file=sys.stderr)
        return 1

    total = sum(p.stat().st_size for p in files)
    html_total = sum(p.stat().st_size for p in html)
    en_sizes = [
        p.stat().st_size
        for p in html
        if p.relative_to(public).as_posix().startswith("en/")
    ]
    other_sizes = [
        p.stat().st_size
        for p in html
        if not p.relative_to(public).as_posix().startswith("en/")
    ]

    # 主题源目录口径（与原 Node 版一致）：CSS/JS/MathJax 从 themes/<theme>/static
    # 统计，而不是从产物目录；产物里同名文件可能被站点覆盖或重复。
    theme_static = theme / "static"
    css_dir = theme_static / "css"
    js_dir = theme_static / "js"
    css_files = sorted(css_dir.glob("*.css")) if css_dir.is_dir() else []
    js_files = sorted(js_dir.glob("*.js")) if js_dir.is_dir() else []
    fonts_css = [css_dir / "fonts.css"] if (css_dir / "fonts.css").is_file() else []
    mathjax_file = theme_static / "mathjax" / "tex-svg.js"
    sre_worker = theme_static / "mathjax" / "sre" / "speech-worker.js"
    # MathJax 4 的动态字形分片（自托管，替代 CDN）：整包体积计入预算。
    font_pkg = theme_static / "mathjax" / "fonts" / "mathjax-newcm-font"
    font_files = (
        [font_pkg / "package.json", font_pkg / "svg.js"]
        + sorted((font_pkg / "svg" / "dynamic").glob("*.js"))
        if font_pkg.is_dir()
        else []
    )
    font_files = [p for p in font_files if p.is_file()]

    metrics = {
        "public_mb": mb(total),
        "html_mb": mb(html_total),
        "html_count": len(html),
        "en_p95_kb": kb(percentile(en_sizes, 0.95)),
        "other_p95_kb": kb(percentile(other_sizes, 0.95)),
        "max_html_kb": kb(max((p.stat().st_size for p in html), default=0)),
        "fonts_css_gzip_kb": kb(sum(gzip_size(p) for p in fonts_css)),
        "css_gzip_kb": kb(sum(gzip_size(p) for p in css_files)),
        "js_gzip_kb": kb(sum(gzip_size(p) for p in js_files)),
        "mathjax_gzip_kb": kb(gzip_size(mathjax_file) if mathjax_file.is_file() else 0),
        "mathjax_fonts_gzip_kb": kb(sum(gzip_size(p) for p in font_files)),
        "sre_worker_gzip_kb": kb(gzip_size(sre_worker) if sre_worker.is_file() else 0),
    }

    failures = [
        f"{key}={metrics[key]} 超过 {limit}"
        for key, limit in LIMITS.items()
        if metrics.get(key, 0) > limit
    ]
    theme_ver = theme / "theme.toml"
    if theme_ver.is_file():
        for line in theme_ver.read_text(encoding="utf-8").splitlines():
            if line.startswith("name ="):
                metrics["theme_name"] = line.split("=", 1)[1].strip().strip('"')
                break

    (public / "metrics.json").write_text(
        json.dumps(metrics, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    for key, value in metrics.items():
        print(f"{key}={value}")
    if failures:
        for failure in failures:
            print(f"预算超限: {failure}", file=sys.stderr)
        return 1
    print("budget=ok")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
