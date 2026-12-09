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
}
