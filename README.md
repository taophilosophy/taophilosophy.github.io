# taophilosophy.github.io

**请勿向本仓的子模块提交 PR；内容与主题的 PR 请分别提交到 <https://github.com/taophilosophy/SEP-CN> 与 <https://github.com/taophilosophy/zola-sep>。**

## 架构

本仓是 GitHub Pages 构建壳：

- `docs/`：SEP-CN 内容子模块（`zh/`、`en/`、`baseline/`、`public/`）。
- `themes/zola-sep`：主题子模块（钉提交；主题只读 front matter 与 section 树）。
- `builder/`：Rust 内容构建器，把 `docs/` 暂存为 Zola `content/`，并注入标题、`lang`、版本钉、SUMMARY 权重。
- `zola.toml`：站点配置；`content/`、`static/`、`public/` 均为构建产物（gitignore）。

```text
docs/（子模块） ──► builder（Rust） ──► content/ + static/
                                      │
                                      ▼
                                  zola build ──► public/ ──► Pagefind ──► Pages
```

## 本地构建

前置：Bun ≥ 1.4、Rust stable、Zola 0.23.6（二进制需在 `PATH`）。

```sh
git clone --recurse-submodules https://github.com/taophilosophy/taophilosophy.github.io
cd taophilosophy.github.io
bun install
bun run build        # builder → zola build → pagefind
bun run serve        # zola serve，本地预览
```

`bun run build` 的三段可单独跑：

```sh
bun run build:content   # cargo run --release --manifest-path builder/Cargo.toml
bun run build:site      # zola build
bun run build:search    # pagefind --site public
```

## 部署

`.github/workflows/deploy.yml`：

- `schedule`（:07/:37）拉 `docs` 子模块到上游最新；指针有变才构建。
- `workflow_dispatch` 的 `sync_docs=true` 手动拉取并部署；`false` 按当前指针重放。
- 主题子模块**不参与 sync**，始终钉在提交上。
- 构建链：Bun 安装依赖 → Rust builder → Zola → Pagefind → `upload-pages-artifact` → `deploy-pages`。

## 内容布局

- `docs/zh/`：中文正文与登记册（`SUMMARY.md`、`mu-lu-s.md`、`shu-yu-biao.md`、`ren-ming-biao.md`、`PROGRESS.md` 等）。
- `docs/en/`：英文 Markdown 镜像。
- `docs/html/`：原始 HTML（冻结，ADR-0062）。
- `docs/public/`：站点静态源（favicon、logo、MathJax）；builder 复制到 `static/` 后由 Zola 发布。
- URL：`/zh/…` 与 `/en/…`；词条为目录式 URL（如 `/zh/a/abduction/`），不做旧 `.html` 迁移。
