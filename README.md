# taophilosophy.github.io

**请勿向本仓的子模块提交 PR；内容与主题的 PR 请分别提交到 <https://github.com/taophilosophy/SEP-CN> 与 <https://github.com/taophilosophy/zola-sep>。**

## 架构

本仓是 GitHub Pages 构建壳：

- `docs/`：SEP-CN 内容子模块（`zh/`、`en/`、`baseline/`、`public/`）。
- `themes/zola-sep`：主题子模块（钉提交）。模板、CSS/JS、MathJax 4.1.3（含 SRE）、中文字体、littlefoot 与 i18n 词典都在主题仓。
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
bun run build        # builder → zola build → pagefind → 侧栏片段 → 预算 metrics
bun run check        # sep-site.toml 契约 + zola check + 站内链接
bun run serve        # zola serve，本地预览
```

`bun run build` 的各段可单独跑：

```sh
bun run build:content   # cargo run --locked --release --manifest-path builder/Cargo.toml
bun run build:site      # zola build --minify
bun run build:search    # pagefind --site public
bun run build:nav       # 从首页抽取 /nav/<lang>.html
bun run build:metrics   # 产物预算与 build-info（超限失败）
bun run test:builder    # cargo test --locked（路径边界、数学契约）
```

浏览器质量测试在 `tests/quality/`，由 `.github/workflows/quality.yml` 在 push/PR 上运行：
CSP 违规、MathJax 两条契约、Pagefind、导航屏焦点陷阱、3 宽×2 主题布局、axe 与零外联。

```sh
bun run test:quality    # Playwright；需先构建主题 demo 并生成 Pagefind 索引
```

## 部署

`.github/workflows/deploy.yml`：

- `schedule`（:07/:37）把 `docs` 与 `themes/zola-sep` 一起拉到上游最新；任一指针有变才构建。
- `workflow_dispatch` 的 `sync_docs=true` 手动拉取并部署；`false` 按当前指针重放。
- 构建链：Bun 安装依赖 → `cargo test` → Rust builder → Zola → `zola check` → Pagefind →
  侧栏片段 → 预算 metrics → `upload-pages-artifact` → `deploy-pages`。
- 部署工作流按 job 收权限：`sync` 才要 `contents: write`，`build` 只读，`deploy` 只要
  `pages: write`＋`id-token: write`；Bun 钉 `1.4.4`，Zola 钉 `0.23.6`。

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
- `docs/public/`：只放站点自有静态物（`favicon.ico`、`logo.svg`、`og-cover.png`）；builder
  对其实施允许清单，未知文件直接失败，避免书稿仓覆盖主题的 `js/`、`css/`、`fonts/`、`mathjax/`。
- URL：zh `/a/abduction/`，en `/en/a/abduction/`；旧 `/zh/…` 由 `aliases` 重定向保留。
