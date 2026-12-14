#!/usr/bin/env bash
# 质量测试前置：重建主题 demo（本地 base_url）与 Pagefind 索引。
# 与 .github/workflows/quality.yml 的 CI 步骤同口径；防止 Playwright 测到
# 线上 CSS/JS（非 hermetic）或陈旧产物（假绿／假红）。
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/../.." && pwd)"
theme="$repo/themes/zola-sep"
(cd "$theme" && zola build --base-url "http://127.0.0.1:${PORT:-4173}/")
"$repo/node_modules/.bin/pagefind" --site "$theme/public"
