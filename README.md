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

前置：Bun ≥ 1.4.5（仅浏览器 QA 与安装 Playwright）、Rust stable、Zola 0.23.6（二进制需在 `PATH`）、Pagefind（`node_modules/.bin/pagefind`）与 `cargo-llvm-cov`（仅覆盖率）。

```sh
git clone --recurse-submodules https://github.com/taophilosophy/taophilosophy.github.io
cd taophilosophy.github.io
bun install
cargo run --locked --release --manifest-path builder/Cargo.toml --bin sep-site-builder -- \
  --docs docs --out content --static static
zola build --minify
cargo run --locked --release --manifest-path builder/Cargo.toml --bin sep-site-tools -- eager-first-image public
./node_modules/.bin/pagefind --site public
cargo run --locked --release --manifest-path builder/Cargo.toml --bin sep-site-tools -- metrics
bun run check        # sep-site.toml 契约 + zola check + 站内链接
bun run serve        # zola serve，本地预览
```

构建链按步拆开（与 `.github/workflows/deploy.yml` 同口径）：

```sh
# 1 内容暂存（docs/ → content/ 与 static/）
cargo run --locked --release --manifest-path builder/Cargo.toml --bin sep-site-builder -- \
  --docs docs --out content --static static
# 2 渲染
zola build --minify
# 3 首屏图片去 loading=lazy（Chrome LazyLoadImageIssue）
cargo run --locked --release --manifest-path builder/Cargo.toml --bin sep-site-tools -- eager-first-image public
# 4 Pagefind 索引
./node_modules/.bin/pagefind --site public
# 5 产物体积预算与 metrics.json（超限退出 1）
cargo run --locked --release --manifest-path builder/Cargo.toml --bin sep-site-tools -- metrics
# 6 构建器单测（路径边界、数学契约、目录）
bun run test:builder
```

浏览器质量测试在 `tests/quality/`，由 `.github/workflows/quality.yml` 在 push/PR 上运行：
CSP 违规、MathJax 两条契约、Pagefind、导航屏焦点陷阱、3 宽×2 主题布局、axe 与零外联。

```sh
bun run test:quality    # Playwright；pretest:quality 自动重建主题 demo（本地 base_url）并生成 Pagefind 索引
```

## 部署

`.github/workflows/deploy.yml`：

- `schedule`（UTC 00:17／06:17／12:17／18:17，每日 4 拍）开窗口，窗口内 `tools/poll-upstream.sh` 每 5 分钟轮询 `docs` 与 `themes/zola-sep`；任一指针有变才构建。
- `workflow_dispatch` 的 `sync_docs=true` 手动拉取并部署；`false` 按当前指针重放。
- 构建链：Rust builder → Zola → `sep-site-tools eager-first-image` → Pagefind → `sep-site-tools metrics` →
  `zola check` → `sep-site-tools linkcheck` → `upload-pages-artifact` → `deploy-pages`。
- 部署工作流按 job 收权限：`sync` 才要 `contents: write`，`build` 只读，`deploy` 只要
  `pages: write`＋`id-token: write`；Zola 钉 `0.23.6`，Pagefind 钉 `1.6.0`（SHA-256 钉值），Bun 只用于浏览器 QA。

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
