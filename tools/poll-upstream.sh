#!/usr/bin/env bash
# 上游变动轮询（壳仓部署链；ADR-0064 增补，2026-12-08）
#
# 背景：壳仓 `deploy.yml` 原用 `cron: "7,37 * * * *"`（每 30 分钟）。实测 59 次运行
# 的中位间隔 8.37 小时、最长 25.3 小时，即高频 cron 被 GitHub 实质降频到约 3 次/天；
# 而低频 cron（内容仓每日 3 次）从未漏拍。故把「检查频率」从 cron 里解耦：
# 低频 cron 只负责开一个窗口，窗口内由本脚本按固定间隔轮询上游。
#
# 用法：WINDOW=<分钟> [INTERVAL=<秒>] bash tools/poll-upstream.sh [仓库根]
#   WINDOW=0    只检查一次（push／手动档的既有行为）
#   输出末行 `changed=true|false`，供 workflow 写 $GITHUB_OUTPUT。
#
# 判定：先 `git ls-remote` 比上游头（廉价），只有真的不同才 `submodule update`；
# 更新后仍以 `git diff --quiet` 为准，避免竞态下的假阳性。

set -uo pipefail

WINDOW="${WINDOW:-0}"
INTERVAL="${INTERVAL:-300}"
ROOT="${1:-.}"

DOCS_URL="${DOCS_URL:-https://github.com/taophilosophy/SEP-CN.git}"
THEME_URL="${THEME_URL:-https://github.com/taophilosophy/zola-sep}"

cd "$ROOT" || { echo "changed=false" >&2; exit 2; }

deadline=$(( $(date +%s) + WINDOW * 60 ))

while :; do
    up_docs=$(git ls-remote "$DOCS_URL" refs/heads/main 2>/dev/null | cut -f1)
    up_theme=$(git ls-remote "$THEME_URL" refs/heads/main 2>/dev/null | cut -f1)
    cur_docs=$(git rev-parse "HEAD:docs" 2>/dev/null || true)
    cur_theme=$(git rev-parse "HEAD:themes/zola-sep" 2>/dev/null || true)

    if [ -n "$up_docs" ] && [ -n "$up_theme" ] \
        && { [ "$up_docs" != "$cur_docs" ] || [ "$up_theme" != "$cur_theme" ]; }; then
        echo "上游指针变化：docs ${cur_docs:0:7} -> ${up_docs:0:7}；themes ${cur_theme:0:7} -> ${up_theme:0:7}"
        if ! git submodule update --init --remote docs themes/zola-sep >&2; then
            echo "submodule update 失败（下一拍重试）" >&2
        elif ! git diff --quiet; then
            echo "changed=true"
            exit 0
        fi
    fi

    if [ "$(date +%s)" -ge "$deadline" ]; then
        echo "changed=false"
        exit 0
    fi
    sleep "$INTERVAL"
done
