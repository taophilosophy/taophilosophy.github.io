#!/usr/bin/env bash
# 上游变动轮询（壳仓部署链；ADR-0064 增补，2026-12-08）
#
# 背景：壳仓 `deploy.yml` 原用 `cron: "7,37 * * * *"`（每 30 分钟）。实测 59 次运行
# 的中位间隔 8.37 小时、最长 25.3 小时，即高频 cron 被 GitHub 实质降频到约 3 次/天；
# 而低频 cron（内容仓每日 3 次）从未漏拍。故把「检查频率」从 cron 里解耦：
# 低频 cron 只负责开一个窗口，窗口内由本脚本按固定间隔轮询上游。
#
# 用法：WINDOW=<分钟> [INTERVAL=<秒>] bash tools/poll-upstream.sh [仓库根]
#   WINDOW=0    只检查一次（手动档／`sync_docs=false` 的既有行为）
#   成功末行 `changed=true|false`，供 workflow 写 $GITHUB_OUTPUT；
#   上游读取/更新失败时**不输出 `changed=false`**，以退出码 3 显式失败
#   （2026-12-25 审计补遗：旧实现 ls-remote 失败当作空串，窗口结束静默 changed=false）。
#
# 判定：先 `git ls-remote` 比上游头（廉价），只有真的不同才 `submodule update`；
# 更新后仍以 `git diff --quiet` 为准，避免竞态下的假阳性。
#
# 有变即输出 `changed=true` 并退出，让外层 workflow 立即进入质量前置与构建部署
# （窗口只负责“等第一次变化”；一次部署完成后由下一个 6 小时 cron 再开新窗口）。
# 子模块定位到上游 main 的确切提交并尽量停在本地 `main` 分支（2026-12-09 用户要求，
# 避免游离 HEAD）：全新克隆无本地 `main` 时从 `origin/main` 建本地 `main`；本地 `main`
# 含未推送/已分叉提交时**不**切回旧 `main`（否则 gitlink 会退回旧指针、`git diff --quiet`
# 误判无变化而漏同步），改为 detached 固定在 `origin/main` 并显式告警。

set -uo pipefail

WINDOW="${WINDOW:-0}"
INTERVAL="${INTERVAL:-300}"
ROOT="${1:-.}"

case "$WINDOW" in ''|*[!0-9]*) echo "error: WINDOW 必须是非负整数（分钟）：$WINDOW" >&2; exit 2 ;; esac
case "$INTERVAL" in ''|*[!0-9]*) echo "error: INTERVAL 必须是正整数（秒）：$INTERVAL" >&2; exit 2 ;; esac
if [[ "$INTERVAL" -lt 1 || "$INTERVAL" -gt 3600 ]]; then
  echo "error: INTERVAL 必须在 1–3600 秒之间：$INTERVAL" >&2
  exit 2
fi
if [[ "$WINDOW" -gt 720 ]]; then
  echo "error: WINDOW 不得超过 720 分钟（12 小时）：$WINDOW" >&2
  exit 2
fi

DOCS_URL="${DOCS_URL:-https://github.com/taophilosophy/SEP-CN.git}"
THEME_URL="${THEME_URL:-https://github.com/taophilosophy/zola-sep}"

cd "$ROOT" || { echo "error: 无法进入仓库根目录：$ROOT" >&2; exit 2; }

# 读单个上游 refs/heads/main 头（失败返回非零，由调用方显式报错）。
# 不用 `| cut -f1` 吞状态：`pipefail` 下赋值返回管道状态，git 失败即非零。
remote_head() {
    local url="$1"
    local out
    if ! out=$(git ls-remote "$url" refs/heads/main 2>/dev/null); then
        return 1
    fi
    out=$(printf '%s\n' "$out" | cut -f1 | head -n1)
    if [[ -z "$out" ]]; then
        return 1
    fi
    printf '%s\n' "$out"
}

# 子模块更新后定位到上游 main 的确切提交，并尽量让工作区停在本地 main 分支：
#   * 本地无 main（全新 CI 子模块克隆）：从 origin/main 建本地 main 并设上游跟踪；
#   * 本地 main 可快进到 origin/main：checkout main + merge --ff-only；
#   * 本地 main 含未推送/已分叉提交（如上游 force-push 重写历史）：绝不 checkout 旧 main
#     （那会把 gitlink 退回旧指针，git diff --quiet 误判无变化而空转到窗口超时），
#     改为 detached 固定在 origin/main 并显式告警；
# 最后硬断言 HEAD == origin/main 的确切 SHA（expected 为 ls-remote 探测值，若上游在探测与
# fetch 之间又推进则以更新的 origin/main 为准并提示）。
# fetch/checkout 失败一律返回非零（旧实现用 `|| true` 静默吞掉，会留下旧指针却被当成成功）。
pin_to_upstream() {
    local path="$1"
    local expected="${2:-}"
    local up mb=0 head
    git -C "$path" rev-parse --git-dir >/dev/null 2>&1 || {
        echo "error: $path 不是 git 仓库" >&2
        return 1
    }
    if ! git -C "$path" fetch --quiet origin main; then
        echo "error: $path 子模块 fetch origin main 失败" >&2
        return 1
    fi
    if ! up=$(git -C "$path" rev-parse --verify origin/main 2>/dev/null); then
        echo "error: $path 子模块缺少 origin/main 引用" >&2
        return 1
    fi
    if [[ -n "$expected" && "$up" != "$expected" ]]; then
        echo "提示：$path origin/main=$up 与 ls-remote 探测值 $expected 不同（上游刚推进，按最新 origin/main 继续）"
    fi
    if git -C "$path" show-ref --verify --quiet refs/heads/main; then
        git -C "$path" merge-base --is-ancestor main origin/main 2>/dev/null || mb=$?
        if [[ "$mb" -eq 0 ]]; then
            if ! git -C "$path" checkout --quiet main; then
                echo "error: $path 切回 main 失败" >&2
                return 1
            fi
            if ! git -C "$path" merge --ff-only --quiet origin/main; then
                echo "error: $path 无法快进到 origin/main" >&2
                return 1
            fi
        elif [[ "$mb" -eq 1 ]]; then
            echo "警告：$path 的本地 main 含未推送/已分叉提交，保留本地分支不动，工作区固定到 origin/main（此分叉场景为游离 HEAD）" >&2
            if ! git -C "$path" checkout --quiet --detach origin/main; then
                echo "error: $path 无法检出 origin/main" >&2
                return 1
            fi
        else
            echo "error: $path 无法判定本地 main 与 origin/main 的祖先关系（merge-base 退出码 $mb）" >&2
            return 1
        fi
    else
        if ! git -C "$path" checkout --quiet -B main origin/main; then
            echo "error: $path 无法从 origin/main 建本地 main" >&2
            return 1
        fi
        git -C "$path" branch --quiet --set-upstream-to=origin/main main 2>/dev/null || true
    fi
    head=$(git -C "$path" rev-parse HEAD 2>/dev/null || true)
    if [[ "$head" != "$up" ]]; then
        echo "error: $path 未能定位到上游 main 提交（HEAD=$head，origin/main=$up）" >&2
        return 1
    fi
    return 0
}

deadline=$(( $(date +%s) + WINDOW * 60 ))

while :; do
    probe_ok=0

    if ! up_docs=$(remote_head "$DOCS_URL"); then
        echo "error: 读取上游 docs 头失败：$DOCS_URL（refs/heads/main）" >&2
    elif ! up_theme=$(remote_head "$THEME_URL"); then
        echo "error: 读取上游 themes 头失败：$THEME_URL（refs/heads/main）" >&2
    else
        probe_ok=1
        cur_docs=$(git rev-parse "HEAD:docs" 2>/dev/null || true)
        cur_theme=$(git rev-parse "HEAD:themes/zola-sep" 2>/dev/null || true)

        if [[ "$up_docs" != "$cur_docs" || "$up_theme" != "$cur_theme" ]]; then
            echo "上游指针变化：docs ${cur_docs:0:7} -> ${up_docs:0:7}；themes ${cur_theme:0:7} -> ${up_theme:0:7}"
            if ! git submodule update --init --remote docs themes/zola-sep >&2; then
                echo "error: submodule update 失败（下一拍重试）" >&2
                probe_ok=0
            elif ! pin_to_upstream docs "$up_docs" || ! pin_to_upstream themes/zola-sep "$up_theme"; then
                echo "error: 子模块定位上游提交失败（下一拍重试）" >&2
                probe_ok=0
            elif ! git diff --quiet; then
                echo "changed=true"
                exit 0
            fi
        fi
    fi

    if [[ "$(date +%s)" -ge "$deadline" ]]; then
        if [[ "$probe_ok" -eq 1 ]]; then
            echo "changed=false"
            exit 0
        fi
        echo "error: 上游探测/更新失败，窗口结束仍无法判定无变化" >&2
        exit 3
    fi
    sleep "$INTERVAL"
done
