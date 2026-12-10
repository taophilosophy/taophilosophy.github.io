#!/usr/bin/env python3
"""把每页正文第一张图片的 loading=lazy 改为 eager。

Chrome DevTools 的 LazyLoadImageIssue 会在“首屏图片带 loading=lazy”时告警
（页面仍会加载，但属于无意义的懒加载标记）。Zola 的 `lazy_async_image` 是全局
开关，关掉会让 256 图的页面一次性拉全部图片，因此在产物层只改每页第一张：
它本来就在视口内，eager 与浏览器实际行为一致，不增加请求。

只处理 `data-pagefind-body` 之后的第一个 `<img>`，因此幂等：第二次运行时
第一张图片已无 `loading=lazy`，脚本不再改动。
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

IMG = re.compile(r"<img\b[^>]*>", re.IGNORECASE)


def fix_page(html: str) -> str:
    body = html.find("data-pagefind-body")
    if body < 0:
        return html
    match = IMG.search(html, body)
    if not match:
        return html
    tag = match.group(0)
    if "loading=lazy" not in tag and 'loading="lazy"' not in tag:
        return html
    new_tag = tag.replace("loading=lazy", "loading=eager").replace(
        'loading="lazy"', 'loading="eager"'
    )
    return html[: match.start()] + new_tag + html[match.end() :]


def main(argv: list[str]) -> int:
    if len(argv) != 2:
        print("usage: eager_first_image.py <public-dir>", file=sys.stderr)
        return 2
    root = Path(argv[1])
    if not root.is_dir():
        print(f"目录不存在: {root}", file=sys.stderr)
        return 2
    changed = 0
    for path in root.rglob("*.html"):
        if "pagefind" in path.parts:
            continue
        text = path.read_text(encoding="utf-8")
        fixed = fix_page(text)
        if fixed != text:
            path.write_text(fixed, encoding="utf-8", newline="")
            changed += 1
    print(f"eager-first-image: {changed} 个页面已更新")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
