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
#
# 子模块一律留在 `main` 分支（2026-12-09 用户要求，避免游离 HEAD）：
# `submodule update --remote` 默认让子模块进 detached HEAD，所以更新后逐个 checkout main
# 并快进到 origin/main。子模块本地分支若领先远端（有未推送提交）则不硬动，只告警——
# 免得把并行会话的在途工作切走。

set -uo pipefail

WINDOW="${WINDOW:-0}"
INTERVAL="${INTERVAL:-300}"
ROOT="${1:-.}"

case "$WINDOW" in ''|*[!0-9]*) echo "error: WINDOW 必须是非负整数（分钟）：$WINDOW" >&2; exit 2 ;; esac
case "$INTERVAL" in ''|*[!0-9]*) echo "error: INTERVAL 必须是正整数（秒）：$INTERVAL" >&2; exit 2 ;; esac
if [ "$INTERVAL" -lt 1 ] || [ "$INTERVAL" -gt 3600 ]; then
  echo "error: INTERVAL 必须在 1–3600 秒之间：$INTERVAL" >&2
  exit 2
fi
if [ "$WINDOW" -gt 720 ]; then
  echo "error: WINDOW 不得超过 720 分钟（12 小时）：$WINDOW" >&2
  exit 2
fi

DOCS_URL="${DOCS_URL:-https://github.com/taophilosophy/SEP-CN.git}"
THEME_URL="${THEME_URL:-https://github.com/taophilosophy/zola-sep}"

cd "$ROOT" || { echo "changed=false" >&2; exit 2; }

# 子模块更新后回到 main 并快进到 origin/main；本地 main 有未推送提交则只告警、不快进。
#
# 注意：`submodule update --remote` 会把子模块检出到目标提交（detached），此时本地
# `main` 分支的跟踪信息可能尚未更新，直接比 `origin/main..main` 会误报“领先”。
# 所以先 fetch origin，再用 `merge-base --is-ancestor` 判本地 main 是否真含远端没有的提交。
pin_to_main() {
    local path="$1"
    git -C "$path" rev-parse --git-dir >/dev/null 2>&1 || return 0
    git -C "$path" show-ref --verify --quiet refs/heads/main || return 0
    git -C "$path" fetch --quiet origin main >&2 2>&1 || true
    if ! git -C "$path" show-ref --verify --quiet refs/remotes/origin/main; then
        return 0
    fi
    # 本地 main 是否含 origin/main 没有的提交（真领先）？
    if ! git -C "$path" merge-base --is-ancestor main origin/main 2>/dev/null; then
        echo "警告：$path 的本地 main 有未推送提交，保持现状不快进" >&2
        git -C "$path" checkout --quiet main >&2 2>&1 || true
        return 0
    fi
    git -C "$path" checkout --quiet main >&2 2>&1 || return 0
    git -C "$path" merge --ff-only --quiet origin/main >&2 2>&1 || true
}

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
        else
            pin_to_main docs
            pin_to_main themes/zola-sep
            if ! git diff --quiet; then
                echo "changed=true"
                exit 0
            fi
        fi
    fi

    if [ "$(date +%s)" -ge "$deadline" ]; then
        echo "changed=false"
        exit 0
    fi
    sleep "$INTERVAL"
done
