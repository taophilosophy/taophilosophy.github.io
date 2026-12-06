# taophilosophy.github.io

**请勿向本仓的子模块提交 PR；内容与主题的 PR 请分别提交到 <https://github.com/taophilosophy/SEP-CN> 与 <https://github.com/taophilosophy/zola-sep>。**

## 架构

本仓是 GitHub Pages 构建壳：

- `docs/`：SEP-CN 内容子模块（`zh/`、`en/`、`baseline/`、`public/`）。
- `themes/zola-sep`：主题子模块（钉提交）。模板、CSS/JS、MathJax、中文字体、littlefoot 与 `i18n/` 都在主题仓。
- `builder/`：Rust 内容构建器，把 GitBook 布局的 `docs/` 暂存为 Zola `content/`（原生多语言、显式 URL、锚点、作者、日期、版本钉）。构建器不读站点身份。
- `zola.toml`：Zola 引擎配置（`base_url`、`default_language` + `[languages]`、Markdown、slugify、link_checker）；不含品牌与导航。
- `sep-site.toml`：SEP 站点身份（品牌、副标题、导航、仓库、编辑入口、分享图）；主题在渲染时用 Zola `load_data` 读取，按语言取值。
- 三层分工：**主题**（模板/样式/文案/i18n 默认值）／**Zola 配置**（引擎与语言）／**SEP 站点身份**（`sep-site.toml`），互不复制。
- `content/`、`static/`、`public/` 均为构建产物（gitignore）。

```text
docs/（子模块） ──► builder（Rust） ──► content/ + static/
                                      │
                                      ▼
                                  zola build ──► public/ ──► Pagefind ──► Pages
                                      ▲
                     sep-site.toml ───┘（主题 load_data；builder 不读）
```

## 本地构建

前置：Bun ≥ 1.4、Rust stable、Zola 0.23.6（二进制需在 `PATH`）。

```sh
git clone --recurse-submodules https://github.com/taophilosophy/taophilosophy.github.io
cd taophilosophy.github.io
bun install
bun run build        # builder → zola build → pagefind
bun run check        # zola check --skip-external-links（站内链接与锚点）
bun run serve        # zola serve，本地预览
```

`bun run build` 的三段可单独跑：

```sh
bun run build:content   # cargo run --release --manifest-path builder/Cargo.toml
bun run build:site      # zola build --minify
bun run build:search    # pagefind --site public
```

## 部署

`.github/workflows/deploy.yml`：

- `schedule`（:07/:37）拉 `docs` 子模块到上游最新；指针有变才构建。
- `workflow_dispatch` 的 `sync_docs=true` 手动拉取并部署；`false` 按当前指针重放。
- 主题子模块**不参与 sync**，始终钉在提交上。
- 构建链：Bun 安装依赖 → Rust builder → Zola → `zola check` → Pagefind → `upload-pages-artifact` → `deploy-pages`。

## 内容布局（GitBook 兼容）

| GitBook 约定 | 站点行为 |
| ---- | ---- |
| `README.md` | 目录的 section 首页（`_index.md`） |
| `SUMMARY.md` | 目录顺序与分组（`weight` / 卷名）；构建器读取，不发布 |
| `SUMMARY-en.md` | 同上，英文侧忽略 |
| `<letter>/<slug>.md` | 词条页 `/a/abduction/` |
| `assets/` | 词条图片；zh → `/assets/…`，en → `/en/assets/…` |

- `docs/zh/`：中文正文与登记册；默认语言，输出在站点根。
- `docs/en/`：英文 Markdown 镜像，输出在 `/en/`。
- `docs/html/`：原始 HTML（冻结，ADR-0062）。
- `docs/public/`：只放站点自有静态物（`favicon.ico`、`logo.svg`）；主题级资源（MathJax、字体、littlefoot）在主题仓。
- URL：zh `/a/abduction/`，en `/en/a/abduction/`；旧 `/zh/…` 由 `aliases` 重定向保留。
