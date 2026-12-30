# 安全策略（SECURITY.md）

本仓是 SEP-CN 阅读站的部署壳：主题与构建器在 `themes/zola-sep` 子模块（`sepctl`）、部署与质量工作流（`.github/workflows/`）、
上游轮询（`tools/poll-upstream.sh`）与站点配置（`zola.toml` 的 `[extra.sep]` / `[extra.sep.site]`）。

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
- `security.txt`（RFC 9116）由部署链在产物根生成：`/.well-known/security.txt` 为标准位置，
  `/security.txt` 为兼容副本（两处 `Canonical` 并列，`Expires` 按构建日 +180 天动态滚动，
  `Contact`/`Policy` 指本构建壳仓自身而非其他仓库）。`upload-pages-artifact` 显式开启
  `include-hidden-files: true` 之前有“点文件白名单断言”步骤，仅允许
  `public/.well-known/security.txt` 一个点路径，任何其他隐藏文件（`.env` 等）都会使构建失败。
  根因订正：此前 `/.well-known/security.txt` 404 并非 GitHub Pages 不发布点目录（Pages 正常
  提供，Zola 也正常复制），而是 `upload-pages-artifact@v5` 默认 `include-hidden-files: false`
  在 tar 打包阶段以 `--exclude=.[^/]*` 整枝剔除；旧文档中“Pages 不发布点目录”的表述已作废。
- 信任模型：`docs/`、`themes/zola-sep/` 的 `main` 上游提交经壳仓 sync 自动部署（ADR-0064）——
  上游 `main` 即构建信任根（SECURITY-AUDIT-2026-12-09 SEC-08 已接受）；仓库设置已启用
  `sha_pinning_required`、默认工作流令牌 `read`、`allowed_actions` 白名单。
- 站点身份配置来自本仓 `zola.toml` 的 `[extra.sep.site]`（可信）；`sepctl check-site` 校验其身份字面量与 scheme（旧 `site.toml`/`sep-site.toml` 仅作兼容读取）。
- 工具链供应链：Windows 本地构建使用 LLVM 原生 `x86_64-pc-windows-gnullvm` + llvm-mingw
  （钉版 `20261104`，SHA-256 校验），不使用 MSVC 工具链、不引入 GNU 工具；Rust 工具链滚动
  stable（见 SEP-CN 仓 ADR-0134）。构建 job 在 ubuntu runner 上执行，Zola 0.23.6 与 Pagefind
  1.6.0 extended 均按钉值安装。

## 已知非漏洞

- GitHub Pages 不提供自定义响应头（无 `X-Frame-Options`／`Referer-Policy`／CSP 响应头；
  HSTS 由 Pages 提供）——2026-12-09 审计 SEC-07，已接受。
- SEC-08 已部分收口：G29 渲染残留扫描现跟随 `docs/` 子模块当前指针，以 `cargo run --locked`
  运行（此前钉提交 `ed748533a` 的写法在 2026-12-23 上游历史改写后对象消失，已撤回并记录于
  `deploy.yml` 注释），不再单独 checkout 历史提交；构建 job 以 `themes/zola-sep/tools` 的
  `sepctl`（主题子模块 main）做产物后处理与门禁，属同一信任模型残余（分支保护按用户
  裁定仅保留 deletion + non_fast_forward，故按“上游 main 即信任根”记录）。

## CodeQL 告警处置（2026-12-21）

本仓 CodeQL default setup 现仅分析 `actions` 语言（2026-12-20 起）；2026-12-09／14 旧分析
（commit `11b10767a`）留下的 74 条开放告警于 2026-12-21 逐条驳回留档（0 条开放）：

| 规则 | 条数 | 位置 | 驳回理由 |
| ---- | ---- | ---- | ---- |
| `py/path-injection` | 19 | `tools/metrics.py`、`tools/linkcheck.py`、`tools/eager_first_image.py` | won't fix：文件已删除（站点工具迁 Rust，commit `c193705`）；当前树无此文件 |
| `rust/path-injection` | 2 | `builder/src/bin/site_tools.rs` | won't fix：同上，`site_tools` 已随 `c193705` 删除 |
| `rust/path-injection` | 45 | `builder/tests/security.rs`、`builder/src/main.rs` 的 `#[cfg(test)]` 模块、`builder/src/toc_build.rs` 的 `#[cfg(test)]` 模块 | used in tests：路径边界回归用例故意传入越界路径断言被拒绝，或 temp_dir 夹具读写 |
| `rust/log-injection` | 4 | `builder/src/main.rs`、`builder/tests/security.rs` 测试代码 | used in tests |
| `rust/unsafe-deserialization` | 1 | `builder/src/toc_build.rs` 测试代码 | used in tests |
| `rust/path-injection` | 8 | `builder/src/main.rs`、`builder/src/toc_build.rs` 生产路径 | won't fix：本地构建器 CLI；`docs` 为可信子模块输入（见上「信任模型」），输出经 `guarded_output`／`safe_output_dir` 边界校验、`walk_dir`／`copy_dir` 拒符号链接，仓库不以服务形态暴露 |

## SonarQube Cloud 告警范围（2026-12-21）

本仓 SonarQube Cloud 项目走 Automatic Analysis（GitHub App，无 CI 工作流）。此前把 `docs/`
（SEP-CN 子模块）与 `themes/zola-sep/`（主题子模块）一并扫入，产生 150 条落在子模块历史脚本／
测试快照上的告警（这些文件由各自仓库的 SonarQube Cloud 项目负责）。现由仓库根
`.sonarcloud.properties` 的 `sonar.exclusions=docs/**,themes/**` 排除两个子模块，壳仓只分析
自有代码（`tests/`、`.github/`、`tools/poll-upstream.sh`、`zola.toml` 与根级文档；原 `builder/` 已迁入主题仓 `tools/sepctl-site`）。
