//! 构建期目录生成：扫描已暂存的 content/ 页面，产出两套按卷 TOC。
//!
//! 与 `toc.rs` 的分工：`toc.rs` 只做纯解析与序列化（可单测），本模块负责
//! 文件系统扫描、卷切分与写盘。输入是构建器自己刚写出的 `content/`，
//! 因此页面集合与最终站点完全一致（不会漏掉未列入 SUMMARY 的补充材料）。

use crate::toc::{self, AliasIndex, BuildReport, PageRef, Toc};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

/// 默认语言：zh 在站点根，其它语言在 `/<lang>/` 下。
const DEFAULT_LANGUAGE: &str = "zh";

/// 卷（顶层目录）→ 页面列表。
pub type Volumes = BTreeMap<String, Vec<PageRef>>;

/// 扫描结果：卷集合 + 无卷属的根页面。
pub type PageScan = (Volumes, Vec<PageRef>);

/// 扫描某语言的全部页面，按卷（顶层目录）分组。
///
/// content/ 里两种语言同目录、用 `.en.md` 后缀区分（zh 无后缀），因此这里是
/// 全树扫描后按后缀过滤，而不是只看 `content/<lang>/`。
/// 返回 `(卷 → 页面列表, 根页面列表)`；无 `/` 的根页（术语表、关于等）
/// 单独返回，避免被当成"伪卷"生成只含空分组的目录。页面按最终 URL 稳定排序。
pub fn collect_pages(out: &Path, lang: &str) -> Result<PageScan, String> {
    let root = out.to_path_buf();
    let mut volumes: Volumes = BTreeMap::new();
    let mut roots: Vec<PageRef> = Vec::new();
    if !root.is_dir() {
        return Ok((volumes, roots));
    }
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        let mut entries: Vec<_> = fs::read_dir(&dir)
            .map_err(|e| format!("读 {} 失败: {e}", dir.display()))?
            .filter_map(|e| e.ok())
            .collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let path = entry.path();
            let ft = entry.file_type().map_err(|e| e.to_string())?;
            if ft.is_symlink() {
                return Err(format!("{} 是符号链接，拒绝处理", path.display()));
            }
            if ft.is_dir() {
                stack.push(path);
                continue;
            }
            if path.extension().and_then(|s| s.to_str()) != Some("md") {
                continue;
            }
            let rel = match path.strip_prefix(&root) {
                Ok(rel) => rel,
                Err(_) => continue,
            };
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            // 按语言后缀筛选：zh 走无后缀文件，en 走 `.en.md`。
            let is_en = rel_str.ends_with(".en.md");
            if (lang == DEFAULT_LANGUAGE) == is_en {
                continue;
            }
            // 跳过索引与生成物
            if rel_str.ends_with("_index.md") || rel_str.ends_with("_index.en.md") {
                continue;
            }
            let key = logical_key(lang, &rel_str)?;
            let title = read_title(&path).unwrap_or_else(|| key.clone());
            let page = PageRef {
                href: url_for_key(lang, &key),
                key: key.clone(),
                title,
            };
            match key.split_once('/') {
                Some((volume, _)) => volumes.entry(volume.to_string()).or_default().push(page),
                None => roots.push(page),
            }
        }
    }
    for pages in volumes.values_mut() {
        pages.sort_by(|a, b| a.href.cmp(&b.href));
    }
    roots.sort_by(|a, b| a.href.cmp(&b.href));
    Ok((volumes, roots))
}

/// 暂存文件名 → 语言无关键：去掉 `.en.md` 与 `en/` 前缀、`.md` 后缀。
fn logical_key(lang: &str, rel: &str) -> Result<String, String> {
    let mut name = rel.to_string();
    if lang != DEFAULT_LANGUAGE {
        let suffix = format!(".{lang}.md");
        if !name.ends_with(&suffix) {
            return Err(format!("{name} 缺少语言后缀 {suffix}"));
        }
        name.truncate(name.len() - suffix.len());
    } else {
        let Some(stripped) = name.strip_suffix(".md") else {
            return Err(format!("{name} 不是 Markdown"));
        };
        name = stripped.to_string();
    }
    if name.is_empty() {
        return Err(format!("{rel} 归一化后为空"));
    }
    Ok(name)
}

/// 卷名只允许普通路径组件：非空、非 `.`/`..`、不含 `/`、`\` 与控制字符。
fn safe_volume(value: &str) -> bool {
    !value.is_empty()
        && value != "."
        && value != ".."
        && !value.contains('/')
        && !value.contains('\\')
        && !value.chars().any(char::is_control)
}

/// 语言无关键 → 站内 URL（与 builder 的 url_for 保持一致）。
fn url_for_key(lang: &str, key: &str) -> String {
    let mut url = String::from("/");
    if lang != DEFAULT_LANGUAGE {
        url.push_str(lang);
        url.push('/');
    }
    url.push_str(key);
    url.push('/');
    url
}

/// 取页面 front matter 的 title；读不到返回 None。
fn read_title(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let mut lines = text.lines();
    if lines.next()?.trim() != "+++" {
        return None;
    }
    for line in lines {
        let line = line.trim();
        if line == "+++" {
            break;
        }
        if let Some(rest) = line.strip_prefix("title = ") {
            let value = rest.trim();
            if let Some(inner) = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
                return Some(inner.replace("\\\"", "\""));
            }
        }
    }
    None
}

/// 为某语言生成全部卷的两套目录并写盘。
///
/// `summary_markdown`：zh 用 `docs/zh/SUMMARY.md`；en 没有独立 SUMMARY 时传 None
/// （英文侧按标题排序，分类目录同样可用 mu-lu-s 的分组）。
pub fn write_all(
    out: &Path,
    lang: &str,
    volumes: &Volumes,
    roots: &[PageRef],
    summary_markdown: Option<&str>,
    catalog_markdown: &str,
    aliases: &AliasIndex,
) -> Result<(), String> {
    let mut report_total = BuildReport::default();
    // 先建全站目录：SUMMARY 第一个 `##` 之前的条目（结构上无卷属）组成前言组，
    // 供根页回退，并注入每卷目录首位（术语表/人名表等处处可达）。
    let mut preamble: Option<toc::Node> = None;
    let summary = summary_markdown.unwrap_or("");
    let all: Vec<PageRef> = volumes
        .values()
        .flatten()
        .chain(roots.iter())
        .cloned()
        .collect();
    if !all.is_empty() {
        let (mut global, _) = toc::build_summary_toc("", lang, summary, &all, aliases);
        global.book = String::new();
        // 只保留当前语言真实存在的页面节点：英文侧没有术语表/关于等中文页，
        // 不能让它们以无链接标题的形式混进每卷侧栏。
        let lang_keys: BTreeSet<&str> = all.iter().map(|p| p.key.as_str()).collect();
        for group in &mut global.groups {
            if group.title.is_empty() {
                group
                    .children
                    .retain(|n| n.key.as_deref().is_some_and(|k| lang_keys.contains(k)));
            }
        }
        // 空的前言组没有渲染价值，去掉（英文侧可能全部落空）。
        global
            .groups
            .retain(|g| !g.title.is_empty() || !g.children.is_empty());
        preamble = global
            .groups
            .iter()
            .find(|g| g.title.is_empty() && !g.children.is_empty())
            .cloned();
        write_toc(out, &format!("toc.{lang}.json"), &global)?;
    }
    for (volume, pages) in volumes {
        if pages.is_empty() {
            continue;
        }
        // 卷名来自暂存目录名，直接拼进 TOC 文件名；拒绝路径分隔符、`..`
        // 与控制字符，避免把 toc.* 写到 content/ 之外。
        if !safe_volume(volume) {
            return Err(format!("不安全的卷目录名: {volume}"));
        }
        let (mut summary_toc, report) =
            toc::build_summary_toc(volume, lang, summary, pages, aliases);
        if let Some(pre) = &preamble {
            summary_toc.groups.insert(0, pre.clone());
        }
        write_toc(out, &format!("toc.doc.{volume}.{lang}.json"), &summary_toc)?;
        report_total.missing_pages += report.missing_pages;
        report_total.aliases_resolved += report.aliases_resolved;
        report_total.aliases_ambiguous += report.aliases_ambiguous;
        report_total.aliases_unresolved += report.aliases_unresolved;
        report_total.extra_pages += report.extra_pages;

        let (catalog_toc, report) = toc::build_catalog_toc(volume, catalog_markdown, pages);
        write_toc(
            out,
            &format!("toc.catalog.{volume}.{lang}.json"),
            &catalog_toc,
        )?;
        report_total.missing_pages += report.missing_pages;
        report_total.extra_pages += report.extra_pages;
    }
    println!(
        "toc.lang={lang} volumes={} aliases_found={} aliases_ambiguous={} aliases_unresolved={} missing={} extra={}",
        volumes.len(),
        report_total.aliases_resolved,
        report_total.aliases_ambiguous,
        report_total.aliases_unresolved,
        report_total.missing_pages,
        report_total.extra_pages
    );
    Ok(())
}

fn write_toc(out: &Path, name: &str, toc: &Toc) -> Result<(), String> {
    let path = out.join(name);
    fs::write(&path, toc::to_json(toc)).map_err(|e| format!("写 {} 失败: {e}", path.display()))
}

/// 分类目录页（`mu-lu-s`）自己的侧栏目录：正文 H1 分类 → 页内锚点。
///
/// 该页跨全部卷，按卷生成的 `toc.catalog.*.json` 没有它的位置；而它的正文
/// 结构本身就是分类树（H1 是顶层分类）。这里只取 H1，写成一份 per-doc 的
/// `toc.doc.<doc_key>.<lang>.json`：主题按文档目录直出，条目链接为
/// `#<页内锚点>`，随页面滚动高亮当前分类。正文没有 H1 时不写文件，回退
/// 主题原有的全站目录。
pub fn write_catalog_page_toc(out: &Path, lang: &str, doc_key: &str) -> Result<(), String> {
    let file = if lang == DEFAULT_LANGUAGE {
        format!("{doc_key}.md")
    } else {
        format!("{doc_key}.{lang}.md")
    };
    let path = out.join(&file);
    if !path.is_file() {
        return Ok(());
    }
    let text = fs::read_to_string(&path).map_err(|e| format!("读 {} 失败: {e}", path.display()))?;
    let body = strip_staged_front_matter(&text);
    let items = catalog_h1_items(body, doc_key);
    if items.is_empty() {
        return Ok(());
    }
    let toc = Toc {
        version: toc::TOC_VERSION,
        book: doc_key.to_string(),
        title: read_title(&path),
        // 空标题顶层分组：主题直接平铺子项，不渲染分组头。
        groups: vec![toc::Node {
            title: String::new(),
            children: items,
            ..toc::Node::default()
        }],
    };
    write_toc(out, &format!("toc.doc.{doc_key}.{lang}.json"), &toc)
}

/// 去掉构建器自己写的 TOML front matter。
fn strip_staged_front_matter(text: &str) -> &str {
    let Some(rest) = text.strip_prefix("+++") else {
        return text;
    };
    let Some(pos) = rest.find("\n+++") else {
        return text;
    };
    let after = &rest[pos + 4..];
    after.strip_prefix('\n').unwrap_or(after)
}

/// 收集正文 H1 分类（跳过代码块），每个标题取显式锚点或按标题 slug 兜底。
fn catalog_h1_items(body: &str, doc_key: &str) -> Vec<toc::Node> {
    let mut items = Vec::new();
    let mut in_fence = false;
    for line in body.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let Some(rest) = line.strip_prefix("# ") else {
            continue;
        };
        let (title, explicit) = split_heading_anchor(rest);
        if title.is_empty() {
            continue;
        }
        let anchor = match explicit {
            Some(id) => id.to_string(),
            None => crate::heading_slug(title),
        };
        if anchor.is_empty() {
            continue;
        }
        let key = format!("{doc_key}#{anchor}");
        items.push(toc::Node {
            title: title.to_string(),
            href: Some(format!("#{anchor}")),
            key: Some(key.clone()),
            keys: vec![key],
            ..toc::Node::default()
        });
    }
    items
}

/// 标题 → (文字, 显式锚点)；识别构建器注入的尾部 `{#id}`。
fn split_heading_anchor(text: &str) -> (&str, Option<&str>) {
    let text = text.trim_end();
    if text.ends_with('}') {
        if let Some(pos) = text.rfind("{#") {
            let id = &text[pos + 2..text.len() - 1];
            if !id.is_empty() && !id.chars().any(char::is_whitespace) {
                return (text[..pos].trim_end(), Some(id));
            }
        }
    }
    (text, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logical_key_strips_language() {
        assert_eq!(logical_key("zh", "a/alpha.md").unwrap(), "a/alpha");
        assert_eq!(logical_key("en", "a/alpha.en.md").unwrap(), "a/alpha");
    }

    #[test]
    fn url_matches_layout() {
        assert_eq!(url_for_key("zh", "a/alpha"), "/a/alpha/");
        assert_eq!(url_for_key("en", "a/alpha"), "/en/a/alpha/");
    }

    #[test]
    fn rejects_unsafe_volume_names() {
        assert!(safe_volume("a"));
        assert!(safe_volume("shu-yu-biao"));
        assert!(!safe_volume(""));
        assert!(!safe_volume("."));
        assert!(!safe_volume(".."));
        assert!(!safe_volume("a/b"));
        assert!(!safe_volume("a\\b"));
        assert!(!safe_volume("a\nb"));
    }

    #[test]
    fn splits_explicit_anchor() {
        assert_eq!(split_heading_anchor("关于 {#关于}"), ("关于", Some("关于")));
        assert_eq!(
            split_heading_anchor("科学、逻辑与数学 {#科学逻辑与数学}"),
            ("科学、逻辑与数学", Some("科学逻辑与数学"))
        );
        assert_eq!(split_heading_anchor("无锚点"), ("无锚点", None));
        assert_eq!(split_heading_anchor("坏锚点 {#}"), ("坏锚点 {#}", None));
    }

    #[test]
    fn catalog_page_items_are_h1_anchors() {
        let body = "* [日志](qian-yan/a.md)\n\n# 前言 {#前言}\n\n* [术语表](shu-yu-biao.md)\n\n## 不是 H1\n\n# 关于 {#关于}\n";
        let items = catalog_h1_items(body, "mu-lu-s");
        let titles: Vec<_> = items.iter().map(|n| n.title.as_str()).collect();
        assert_eq!(titles, ["前言", "关于"]);
        assert_eq!(items[0].href.as_deref(), Some("#前言"));
        assert_eq!(items[0].key.as_deref(), Some("mu-lu-s#前言"));
        assert_eq!(items[1].keys, ["mu-lu-s#关于"]);
    }

    #[test]
    fn catalog_page_items_skip_fenced_headings() {
        let body = "# 真分类 {#真分类}\n\n```\n# 假标题 {#假标题}\n```\n";
        let items = catalog_h1_items(body, "mu-lu-s");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "真分类");
    }

    #[test]
    fn catalog_page_toc_round_trips() {
        let dir = std::env::temp_dir().join(format!("sep-cat-page-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("mu-lu-s.md"),
            "+++\ntitle = \"分类目录\"\n+++\n\n# 前言 {#前言}\n\n* [术语表](x.md)\n",
        )
        .unwrap();
        write_catalog_page_toc(&dir, "zh", "mu-lu-s").unwrap();
        let raw = fs::read_to_string(dir.join("toc.doc.mu-lu-s.zh.json")).unwrap();
        let value: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(value["title"], "分类目录");
        assert_eq!(value["groups"][0]["children"][0]["href"], "#前言");
        assert_eq!(value["groups"][0]["children"][0]["key"], "mu-lu-s#前言");
        fs::remove_dir_all(&dir).ok();
    }
}
