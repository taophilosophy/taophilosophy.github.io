#!/usr/bin/env python3
"""站内链接检查：校验 public/ 下 HTML 的 href/src 是否指向存在的文件，以及锚点是否存在。

Zola 的 `zola check` 只校验 `@/` 源链接与源码锚点，不校验渲染后的 HTML，
因此需要这一步补上真实死链检查。只查站内链接；外链一律跳过。

用法: python3 tools/linkcheck.py [public 目录]
"""

import html
import pathlib
import re
import sys
import urllib.parse
from collections import Counter

ATTR = re.compile(r"""\b(?:href|src)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))""", re.I)
ID = re.compile(r"""\bid\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))""", re.I)
SKIP_SCHEME = ("http://", "https://", "mailto:", "tel:", "javascript:", "data:", "//")
IGNORE = pathlib.Path(__file__).with_name("linkcheck-ignore.txt")

ROOT = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "public").resolve()


def url_of(path: pathlib.Path) -> str:
    rel = path.relative_to(ROOT).as_posix()
    if rel == "index.html":
        return "/"
    if rel.endswith("/index.html"):
        return "/" + rel[: -len("index.html")]
    return "/" + rel


def read_text(path: pathlib.Path) -> str:
    return path.read_text(encoding="utf-8", errors="ignore")


def attrs(pattern: re.Pattern, text: str):
    for m in pattern.finditer(text):
        value = next((g for g in m.groups() if g is not None), "")
        yield html.unescape(value)


def resolve(page_url: str, target: str):
    """返回 (查找候选路径列表, 片段)。"""
    parsed = urllib.parse.urlsplit(target)
    path = parsed.path
    fragment = urllib.parse.unquote(parsed.fragment)
    if not path:
        return [ROOT / page_url.lstrip("/") / "index.html"], fragment
    if path.startswith("/"):
        full = path
    else:
        base = page_url if page_url.endswith("/") else page_url.rsplit("/", 1)[0] + "/"
        full = urllib.parse.urljoin(base, path)
    full = urllib.parse.unquote(full)
    parts = []
    for seg in full.split("/"):
        if seg in ("", "."):
            continue
        if seg == "..":
            if parts:
                parts.pop()
            continue
        parts.append(seg)
    clean = "/" + "/".join(parts)
    if clean.endswith("/"):
        return [ROOT / clean.lstrip("/") / "index.html"], fragment
    base_path = ROOT / clean.lstrip("/")
    if base_path.suffix:
        return [base_path], fragment
    return [ROOT / clean.lstrip("/") / "index.html", base_path.with_suffix(".html")], fragment


def main() -> int:
    if not ROOT.is_dir():
        print(f"找不到目录: {ROOT}", file=sys.stderr)
        return 2

    ignored = set()
    if IGNORE.is_file():
        for line in IGNORE.read_text(encoding="utf-8").splitlines():
            line = line.strip()
            if line and not line.startswith("#") and "|" in line:
                ignored.add(tuple(part.strip() for part in line.split("|", 1)))

    pages = sorted(ROOT.rglob("*.html"))
    id_cache = {}
    broken = []
    checked = 0

    for page in pages:
        page_url = url_of(page)
        text = read_text(page)
        for link in attrs(ATTR, text):
            raw = link.strip()
            if not raw or raw.startswith("#"):
                if raw.startswith("#") and len(raw) > 1:
                    checked += 1
                    frag = urllib.parse.unquote(raw[1:])
                    ids = id_cache.get(page)
                    if ids is None:
                        ids = set(attrs(ID, text))
                        id_cache[page] = ids
                    if frag not in ids:
                        broken.append((page_url, raw, "锚点不存在"))
                continue
            if raw.lower().startswith(SKIP_SCHEME) or raw.startswith("?"):
                continue
            # SEP 站模板图标（Academic Tools 表格里的 symbols/*）不属于词条内容，
            # 本站不镜像；跳过，避免把模板装饰当死链。
            if raw.startswith("../../symbols/"):
                continue
            if "{" in raw or "}" in raw:
                continue
            checked += 1
            candidates, fragment = resolve(page_url, raw)
            target = next((c for c in candidates if c.is_file()), None)
            if target is None:
                broken.append((page_url, raw, "目标不存在"))
                continue
            if fragment and target.suffix == ".html":
                ids = id_cache.get(target)
                if ids is None:
                    ids = set(attrs(ID, read_text(target)))
                    id_cache[target] = ids
                if fragment not in ids:
                    broken.append((page_url, raw, "锚点不存在"))

    before = len(broken)
    broken = [b for b in broken if (b[0], b[1]) not in ignored]
    skipped = before - len(broken)

    print(f"pages={len(pages)} links={checked} broken={len(broken)} ignored={skipped}")
    if broken:
        reasons = Counter(r for _, _, r in broken)
        print("按原因:", dict(reasons))
        for page_url, raw, reason in broken[:40]:
            print(f"  [{reason}] {page_url} -> {raw}")
        if len(broken) > 40:
            print(f"  … 其余 {len(broken) - 40} 条")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
