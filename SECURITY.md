# 安全策略（SECURITY.md）

本仓是 SEP-CN 阅读站的部署壳：Rust 构建器（`builder/`）、部署与质量工作流（`.github/workflows/`）、
上游轮询（`tools/poll-upstream.sh`）与站点配置（`site.toml`／`zola.toml`）。

## 支持版本

| 分支 | 支持 |
| ---- | ---- |
| `main` | ✅（唯一维护分支） |

## 报告漏洞

- 请通过 GitHub 的 **Security → Advisories**（私密）提交，不要开公开 issue，以免在修复前暴露。
- 说明：复现步骤、影响提交、可能的利用路径；如涉及部署链（`deploy.yml`、GitHub Pages、子模块同步），
  说明运行环境（Pages / 本地）。
- 收到后 7 天内确认，并在修复后致谢。

## 安全相关设计要点

- 部署工作流最小权限：顶层 `contents: read`；`sync` 仅 `contents: write`（要 `git push`）；
  `build` 仅 `contents: read`；`deploy` 仅 `pages: write` + `id-token: write`；`quality` 仅 `contents: read`。
- 第三方 action 全 SHA 钉版（40 位 commit）；`sepctl vendor-pins --check` 核对 Pagefind 版本与钉值
  在 `pages.yml`／`gates.yml` 与主题一致；`.github/workflows/pins.yml` 每周核验「钉版 ↔ 上游 tag」。
- Pagefind 二进制以仓库内钉值的 SHA-256 核验（`PAGEFIND_SHA256`），不允许同源 `.sha256`。
- 构建器输入边界：`guarded_output`／`safe_output_dir` 拒绝对路径、`..`、反斜杠与控制字符；
  `walk_dir`／`copy_dir` 拒符号链接；front matter 字段经 `toml_string` 转义。
- 构建 job 的 checkout 不持久化凭据（`persist-credentials: false`）；`sync` job 因需 `git push` 保留（必要）。
- 信任模型：`docs/`、`themes/zola-sep/` 的 `main` 上游提交经壳仓 sync 自动部署（ADR-0064）——
  上游 `main` 即构建信任根（SECURITY-AUDIT-2026-12-09 SEC-08 已接受）；仓库设置已启用
  `sha_pinning_required`、默认工作流令牌 `read`、`allowed_actions` 白名单。
- `site.toml` 来自本仓（可信）；`sepctl check-site` 校验其身份字面量与 scheme。

## 已知非漏洞

- GitHub Pages 不提供自定义响应头（无 `X-Frame-Options`／`Referer-Policy`／CSP 响应头；
  HSTS 由 Pages 提供）——2026-12-09 审计 SEC-07，已接受。
- SEC-08 已部分收口：G29 渲染残留扫描改为在固定提交的 `sep-core`
  （`ed748533a`，2026-12-21）上运行（`git checkout` 后 `cargo run --locked`），
  不再编译执行自动更新的 `docs` main 代码；构建 job 仍以 `themes/zola-sep/tools` 的
  `sepctl`（主题子模块 main）做产物后处理与门禁，属同一信任模型残余（分支保护按用户
  裁定跳过，故按「上游 main 即信任根」记录）。
