# taophilosophy.github.io

《斯坦福哲学百科全书》(SEP) 简体中文阅读站的 GitHub Pages 构建壳。
站点内容在 `docs/`（SEP-CN 内容仓子模块），主题在 `themes/zola-sep`（通用 Zola 主题）；
构建设施全部由主题的 Rust 工具 `sepctl` 提供。

## 工具链与版本

| 项 | 值 |
| ---- | ---- |
| 站点引擎 | Zola **0.23.6**（`theme.toml` 的 `min_version`） |
| 主题构建器 | Rust stable 滚动（当前 1.101.0；`themes/zola-sep/tools` 为 edition 2024／resolver 3） |
| Windows 本地工具链 | **LLVM 原生** `x86_64-pc-windows-gnullvm` + [llvm-mingw](https://github.com/mstorsjo/llvm-mingw)（clang 驱动 + lld）；**不使用 MSVC 工具链，不引入 GNU 工具**（gcc／binutils／MSYS2） |
| 搜索 | Pagefind **1.6.0** extended（SHA-256 钉值校验） |
| 内容与主题 | `docs/` 与 `themes/zola-sep` 子模块均须 `branch = main` |

Windows 本地准备：`rustup set default-host x86_64-pc-windows-gnullvm` 后安装滚动 `stable`
（含 `clippy`／`rustfmt`／`llvm-tools`），并把 llvm-mingw 的 `bin` 加入 `PATH`（钉版 `20261104`，
SHA-256 `552191b5754c49a5a20723276a6fc56541ea1922c4c50b7b669022333fc1b40f`）。配置见
`themes/zola-sep/tools/.cargo/config.toml` 与 SEP-CN 仓 `rules/adr/0134-LLVM原生工具链与MSVC淘汰.md`。

## 构建

需要 Zola 0.23.6、Rust stable、Pagefind（extended 版）：

```sh
# 一条命令完成：GitBook 布局暂存 → zola build → Pagefind → 首图优化 → 检查
cargo run --locked --release --manifest-path themes/zola-sep/tools/Cargo.toml -p sepctl -- \
  site build --minify --check
# 本地预览
zola serve
```

或直接 `cargo run --locked --manifest-path themes/zola-sep/tools/Cargo.toml -p sepctl -- site build --skip-pagefind`。

本地验证（提交前）：

```sh
cargo test --locked --manifest-path themes/zola-sep/tools/Cargo.toml --workspace
cargo run --locked --manifest-path themes/zola-sep/tools/Cargo.toml -p sepctl -- site build --minify --check
(cd themes/zola-sep && cargo run --locked --manifest-path tools/Cargo.toml -p sepctl -- gates --leg linux --run --except browser)
```

Windows 上最后一条改用 `--leg windows`。浏览器级 QA 需要本机 Chrome/Chromium
（`sepctl browser --target local --build --fail-on serious`，见主题文档）。

常见编辑只看三个地方：`zola.toml`（Zola 引擎 + 主题选项 `[extra.sep]` + 站点身份
`[extra.sep.site]`）、`docs/`（内容子模块）、`themes/zola-sep`（主题子模块）；
站点配置不再需要单独的 `site.toml`（旧文件仍被主题兼容读取）。

## 部署

`.github/workflows/deploy.yml` 只有一个构建来源：检出子模块 → 主题复合 action
`site-build`（装 Zola/Rust/Pagefind 并 `sepctl site build --minify --check`）→
体积预算、渲染残留扫描 → 生成 `security.txt`（`.well-known/` + 根路径兼容副本）→
点文件白名单断言 → `upload-pages-artifact`（显式 `include-hidden-files: true`）→
`deploy-pages` → 线上探针验证（`/.well-known/security.txt`、`/security.txt`、
`build-info.json`、首页与真实词条页 `/a/action/`）。
推送 `main` 即部署；定时任务每 6 小时开 320 分钟窗口轮询上游子模块，有变则立即进入质量前置、
构建并部署（单次部署完成后由下一个定时窗口继续轮询）。GitHub 仓库 Settings → Pages →
Source 必须选 **GitHub Actions**。

手动触发：`gh workflow run -R taophilosophy/taophilosophy.github.io deploy.yml`
（默认 `sync_docs=true` 先拉取上游再构建；`-F sync_docs=false` 按当前指针重建）。
`quality.yml` 在部署前跑质量前置（站点构建与 smoke、体积预算、`zola check`、浏览器 QA、
构建器测试）；`push main` 由 `deploy.yml` 的 `quality_gate` 统一调用执行，不再与独立
`quality` 运行重复；PR 与非 main 分支仍由 `quality.yml` 直接触发。

### 安全联系入口（RFC 9116）

生产站由部署链在产物根生成 `/.well-known/security.txt`（标准位置）与 `/security.txt`
（兼容副本，两个 `Canonical` 并列）。`Contact`/`Policy` 指向本构建壳仓
`taophilosophy/taophilosophy.github.io`；`Expires` 每次构建按当前时间 +180 天动态生成。
`upload-pages-artifact` 默认 `include-hidden-files: false` 会把 `.well-known/` 整枝剔除；
本仓显式开启该选项，并在上传前用白名单断言保证 `public/` 只含 `.well-known/security.txt`
这一个点路径，防止误发布 `.env` 等隐藏文件。

## 站点文档

- 主题文档（安装、配置、部署、GitBook 布局、参考手册、标准基线）：
  <https://taophilosophy.github.io/zola-sep/docs/>，源码在 `themes/zola-sep/content/docs/`。
- 内容仓（`docs/`）：词条、目录与说明文档，源码在 SEP-CN 仓（`docs/zh/`、`docs/en/`）。
- 本仓文档：`README.md`（本文件）、`SECURITY.md`、`zola.toml`（站点配置与身份）。

## 内容布局

- `docs/zh/`：默认语言（站点根 `/`）；`docs/en/`：英文镜像（`/en/`）。
- `docs/zh/SUMMARY.md` 定义目录顺序与分组；`docs/zh/mu-lu-s.md` 为分类目录。
- 词条为目录式 URL：`/a/abduction/`（中文）、`/en/a/abduction/`（英文）。
- `docs/html/` 是上游 HTML 冻结副本；`docs/public/` 只放站点自有静态物
  （`favicon.ico`、`logo.svg`、`og-cover.png`）。详细约定见 `themes/zola-sep/content/docs/`。
- 页面渲染转换（剥离重复首发/修订/作者行、文献回列、参考链接本地化等）由
  `sepctl site build` 的 `sep-cn` 预设层完成，不改源文件。

## 许可

见 `LICENSE`；内容与主题各自的许可见 `docs/` 与 `themes/zola-sep/LICENSE`。
