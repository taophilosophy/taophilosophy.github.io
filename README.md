# taophilosophy.github.io

《斯坦福哲学百科全书》(SEP) 简体中文阅读站的 GitHub Pages 构建壳。
站点内容在 `docs/`（SEP-CN 内容仓子模块），主题在 `themes/zola-sep`（通用 Zola 主题）；
构建设施全部由主题的 Rust 工具 `sepctl` 提供。

## 构建

需要 Zola 0.23.6、Rust stable、Pagefind（extended 版）；Windows 上 Rust 工具链为 LLVM 原生
`x86_64-pc-windows-gnullvm` + [llvm-mingw](https://github.com/mstorsjo/llvm-mingw)（clang 驱动 + lld，
不使用 MSVC 工具链、不引入 GNU 工具；配置见 `themes/zola-sep/tools/.cargo/config.toml` 与 SEP-CN 仓
`rules/adr/0134-LLVM原生工具链与MSVC淘汰.md`）：

```sh
# 一条命令完成：GitBook 布局暂存 → zola build → Pagefind → 首图优化 → 检查
cargo run --locked --release --manifest-path themes/zola-sep/tools/Cargo.toml -p sepctl -- \
  site build --minify --check
# 本地预览
zola serve
```

或直接 `cargo run --locked --release --manifest-path themes/zola-sep/tools/Cargo.toml -p sepctl -- site build --skip-pagefind`。

常见编辑只看三个地方：`zola.toml`（Zola 引擎 + 主题选项 `[extra.sep]` + 站点身份
`[extra.sep.site]`）、`docs/`（内容子模块）、`themes/zola-sep`（主题子模块）；
站点配置不再需要单独的 `site.toml`（旧文件仍被主题兼容读取）。

## 部署

`.github/workflows/deploy.yml` 只有一个构建来源：检出子模块 → 主题复合 action
`site-build`（装 Zola/Rust/Pagefind 并 `sepctl site build --minify --check`）→
体积预算、渲染残留扫描 → `upload-pages-artifact` → `deploy-pages`。
推送 `main` 即部署；定时任务每 6 小时开 320 分钟窗口轮询上游子模块，有变则构建并部署。
GitHub 仓库 Settings → Pages → Source 必须选 **GitHub Actions**。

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
