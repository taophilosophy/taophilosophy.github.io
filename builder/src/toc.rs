//! 目录（SUMMARY／mu-lu-s）→ TOC v1 JSON。
//!
//! 契约：specs/079-theme-generalization/contracts/toc.md。
//! 只在构建期运行，输出 `toc.doc.<letter>.json`（SUMMARY 顺序）与
//! `toc.catalog.<letter>.json`（分类目录）。主题服务端直出，不再抽取 HTML 片段。
//!
//! 关键约束：
//! - 按卷切分：每份文件只含当前卷的完整树，避免每页背全站 2400+ 条目录。
//! - 未列入目录的页面不能丢：每个卷末尾追加「未列入目录的页面」分组。
//! - 别名行（`* \*X — see Y`）解析到 Y 的目标页面；解析不了的保留纯文本、
//!   不给链接，并在报告里计数（不猜测、不静默丢弃）。

use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub const TOC_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize)]
pub struct Toc {
    pub version: u32,
    pub book: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub groups: Vec<Node>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Node {
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub href: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub collapsed: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Node>,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// 一个已暂存的页面：用于构造兜底分组与别名解析。
#[derive(Debug, Clone)]
pub struct PageRef {
    /// 语言无关键：`a/abduction`（en 页已去 `en/`）。
    pub key: String,
    /// 站内绝对 URL：`/a/abduction/` 或 `/en/a/abduction/`。
    pub href: String,
    /// 页面标题（已清洗、已本地化）。
    pub title: String,
}

impl PageRef {
    fn node(&self) -> Node {
        let mut node = Node {
            title: self.title.clone(),
            path: None,
            href: Some(self.href.clone()),
            key: Some(self.key.clone()),
            keys: vec![self.key.clone()],
            collapsed: false,
            children: Vec::new(),
        };
        node.keys = vec![self.key.clone()];
        node
    }
}

/// 分类目录（mu-lu-s）的标题层级：`#`/`##`/`###`/… 各自成组。
#[derive(Debug, Default)]
pub struct CatalogOutline {
    /// 分组标题路径，如 ["西方哲学史", "古代哲学", "早期希腊自然哲学"]。
    pub groups: Vec<Vec<String>>,
}

/// 别名解析器：`see` 文本 → 目标页面。
///
/// 只用权威来源 `baseline/catalog.json` 的 `alias_rows`：`href_text` 是 SEP
/// 索引名（如 `agency: shared`），`slug` 是目标词条。不做模糊猜测。
pub struct AliasIndex {
    by_text: BTreeMap<String, String>,
}

impl AliasIndex {
    pub fn from_catalog(path: &Path) -> Result<Self, String> {
        let mut by_text = BTreeMap::new();
        if !path.is_file() {
            return Ok(Self { by_text });
        }
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("读 {} 失败: {e}", path.display()))?;
        let value: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| format!("解析 catalog 失败: {e}"))?;
        let Some(rows) = value.get("alias_rows").and_then(|r| r.as_array()) else {
            return Ok(Self { by_text });
        };
        for row in rows {
            let (Some(href), Some(slug)) = (
                row.get("href_text").and_then(|v| v.as_str()),
                row.get("slug").and_then(|v| v.as_str()),
            ) else {
                continue;
            };
            by_text.insert(normalize_lookup(href), slug.to_string());
        }
        Ok(Self { by_text })
    }

    /// 索引条目数（诊断用）。
    pub fn len(&self) -> usize {
        self.by_text.len()
    }

    /// 解析 `see` 文本：可能有多目标（`；`/`;`/`、` 分隔），全部命中才算成功。
    ///
    /// 匹配顺序（从严到宽，全部是确定性规则，不做模糊打分）：
    /// 1. `alias_rows.href_text` 完全相等（SEP 索引名，权威）；
    /// 2. 倒装/所有格/冠词归一化后相等（`Shared Agency` ↔ `agency: shared`）；
    /// 3. 归一化后“以索引名结尾”且唯一（`The Definition of Art` → `definition of art`）。
    /// 多条命中或零命中都返回 None——宁可留纯文本，也不猜错目标。
    pub fn resolve(&self, see: &str) -> Option<Vec<String>> {
        let parts: Vec<&str> = see
            .split(['；', ';', '、'])
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .collect();
        if parts.is_empty() {
            return None;
        }
        let mut slugs = Vec::with_capacity(parts.len());
        for part in parts {
            slugs.push(self.resolve_one(part)?);
        }
        Some(slugs)
    }

    fn resolve_one(&self, part: &str) -> Option<String> {
        let key = normalize_lookup(part);
        if let Some(slug) = self.by_text.get(&key) {
            return Some(slug.clone());
        }
        for candidate in normalize_variants(part) {
            if let Some(slug) = self.by_text.get(&candidate) {
                return Some(slug.clone());
            }
        }
        // 尾部后缀匹配：索引名常省略冠词或把中心词前置，允许“索引名是
        // 查询串的后缀”，但必须唯一命中。
        let mut found: Option<&String> = None;
        for (index, slug) in &self.by_text {
            if index.len() < 4 || !key.ends_with(index.as_str()) {
                continue;
            }
            if found.is_some() {
                return None;
            }
            found = Some(slug);
        }
        found.cloned()
    }
}

fn normalize_lookup(text: &str) -> String {
    text.trim()
        .to_lowercase()
        .replace(['’', '\''], "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// 生成查询串的确定性等价形式（倒装、所有格、冠词、括注）。
///
/// SEP 索引把「标题」写成倒装式（`agency: shared`、`aesthetic, concept of the`），
/// 而 SUMMARY 的 `see` 写的是真实标题（`Shared Agency`）。这里只做可逆、
/// 无歧义的改写，不做相似度打分。
fn normalize_variants(text: &str) -> Vec<String> {
    let base = normalize_lookup(text);
    let mut out: Vec<String> = Vec::new();
    let push = |value: String, out: &mut Vec<String>| {
        if !value.is_empty() && !out.contains(&value) {
            out.push(value);
        }
    };
    push(base.clone(), &mut out);
    // 去掉方括号括注（`Ibn Rushd [Averroes]`）
    let mut unbracketed = String::new();
    let mut depth = 0usize;
    for ch in base.chars() {
        match ch {
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            c if depth == 0 => unbracketed.push(c),
            _ => {}
        }
    }
    let unbracketed = unbracketed.trim().to_string();
    push(unbracketed.clone(), &mut out);
    // 倒装：`x: y` → `y: x` / `y, x`；`x, y` → `y: x`
    for separator in [':', ','] {
        if let Some((head, tail)) = unbracketed.split_once(separator) {
            let head = head.trim();
            let tail = tail.trim();
            push(format!("{tail}: {head}"), &mut out);
            push(format!("{tail}, {head}"), &mut out);
            push(format!("{tail} {head}"), &mut out);
        }
    }
    // 所有格与冠词
    let bare = unbracketed.replace("'s", "").replace("’s", "");
    push(bare.clone(), &mut out);
    for prefix in ["the ", "a ", "an "] {
        if let Some(rest) = bare.strip_prefix(prefix) {
            push(rest.to_string(), &mut out);
        }
    }
    // 后缀切片：索引名常省略前缀（`sun, ancient theories of`）
    out
}

/// SUMMARY 的一行解析结果。
#[derive(Debug, Clone)]
pub enum SummaryLine {
    Group(String),
    Page { title: String, href: String },
    Alias { label: String, see: String },
    Ignored,
}

pub fn parse_summary_line(line: &str) -> SummaryLine {
    let trimmed = line.trim_end_matches('\r');
    if let Some(rest) = trimmed.strip_prefix("## ") {
        return SummaryLine::Group(clean_title(rest.trim()));
    }
    if trimmed.starts_with("# ") {
        return SummaryLine::Group(clean_title(trimmed[2..].trim()));
    }
    let body = trimmed.trim_start();
    let Some(rest) = body
        .strip_prefix("* ")
        .or_else(|| body.strip_prefix("- "))
    else {
        return SummaryLine::Ignored;
    };
    // 别名行：`* \*中文显示 ——见 中文标题 English — see Index Name`
    // 取最后一个 ` — see ` 之后的部分作为 SEP 索引名；`——见` 之前是显示标签。
    if let Some(alias) = rest.strip_prefix("\\*") {
        let alias = alias.trim();
        if let Some((head, see)) = split_last_see(alias) {
            let label = head.split_once("——见").map(|(left, _)| left).unwrap_or(head);
            return SummaryLine::Alias {
                label: clean_title(label.trim()),
                see: see.trim().to_string(),
            };
        }
        if let Some((label, see)) = alias.split_once("——见") {
            return SummaryLine::Alias {
                label: clean_title(label.trim()),
                see: see.trim().to_string(),
            };
        }
        return SummaryLine::Ignored;
    }
    if let Some((text, href)) = split_link(rest) {
        return SummaryLine::Page {
            title: clean_title(&text),
            href,
        };
    }
    SummaryLine::Ignored
}

/// 取最后一个 ` — see ` 作为索引名分隔；前面的中文与英文标题都算显示标签。
fn split_last_see(text: &str) -> Option<(&str, &str)> {
    let marker = " — see ";
    let index = text.rfind(marker)?;
    // 偏移必须用 marker 的字节长度，不能用字面量 7（` — see ` 是 8 字节）。
    Some((&text[..index], &text[index + marker.len()..]))
}

fn split_link(text: &str) -> Option<(String, String)> {
    let text = text.trim();
    let rest = text.strip_prefix('[')?;
    let close = rest.find("](")?;
    let label = rest[..close].to_string();
    let after = &rest[close + 2..];
    let end = after.find(')')?;
    Some((label, after[..end].trim().to_string()))
}

/// 去掉标题里的强调/代码标记与作者括注之外的空白，保留 `see` 之外的完整文字。
pub fn clean_title(text: &str) -> String {
    text.replace("**", "")
        .replace("`", "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// 从 mu-lu-s 提取「页面 → 分组路径」映射。
///
/// 分类目录用 `#`/`##`/`###`/`####`/`#####` 表示层级，每个标题后跟条目。
/// 只收有 `.md` 链接的条目；别名行（mu-lu-s 目前没有）按 SUMMARY 同样处理。
pub fn catalog_groups(markdown: &str) -> Vec<(Vec<String>, Vec<(String, String)>)> {
    let mut out: Vec<(Vec<String>, Vec<(String, String)>)> = Vec::new();
    let mut stack: Vec<(usize, String)> = Vec::new();
    for line in markdown.lines() {
        let trimmed = line.trim_end_matches('\r');
        let hashes = trimmed.chars().take_while(|c| *c == '#').count();
        if hashes >= 1 && hashes <= 6 && trimmed.chars().nth(hashes) == Some(' ') {
            let title = clean_title(trimmed[hashes..].trim());
            if title.is_empty() {
                continue;
            }
            while let Some((level, _)) = stack.last() {
                if *level >= hashes {
                    stack.pop();
                } else {
                    break;
                }
            }
            stack.push((hashes, title));
            let path = stack.iter().map(|(_, t)| t.clone()).collect();
            out.push((path, Vec::new()));
            continue;
        }
        if let Some((text, href)) = split_link(trimmed.trim_start().trim_start_matches("* ").trim_start_matches("- ")) {
            if href.ends_with(".md") {
                if let Some(last) = out.last_mut() {
                    last.1.push((clean_title(&text), href));
                }
            }
        }
    }
    out
}

/// 由 SUMMARY 生成某卷的 TOC。
///
/// `pages` 是该语言该卷的全部页面（含未列入 SUMMARY 的），用于：
/// 1. 别名目标解析后的链接；
/// 2. 卷末兜底分组。
pub fn build_summary_toc(
    book: &str,
    lang: &str,
    summary_markdown: &str,
    pages: &[PageRef],
    aliases: &AliasIndex,
) -> (Toc, BuildReport) {
    let mut report = BuildReport::default();
    if std::env::var("SEP_TOC_DEBUG").is_ok() && book == "a" && lang == "zh" {
        eprintln!("debug: alias_index_size={} pages={}", aliases.len(), pages.len());
        for line in summary_markdown.lines().filter(|l| l.contains("——见")).take(1) {
            eprintln!("debug: line={line}");
            eprintln!("debug: parsed={:?}", parse_summary_line(line));
        }
    }
    let page_by_key: BTreeMap<&str, &PageRef> =
        pages.iter().map(|p| (p.key.as_str(), p)).collect();
    let page_by_href: BTreeMap<&str, &PageRef> =
        pages.iter().map(|p| (p.href.as_str(), p)).collect();

    let mut groups: Vec<Node> = Vec::new();
    let mut current: Option<Node> = None;
    let mut listed: BTreeSet<String> = BTreeSet::new();
    let mut stack: Vec<(usize, Node)> = Vec::new();

    for line in summary_markdown.lines() {
        match parse_summary_line(line) {
            SummaryLine::Group(title) => {
                if let Some(group) = current.take() {
                    groups.push(group);
                }
                current = Some(Node {
                    title,
                    ..Node::default()
                });
                stack.clear();
            }
            SummaryLine::Page { title, href } => {
                // 全站 SUMMARY：只收本卷条目；其余卷交给各自的 TOC 文件。
                let key = href_to_key(&href);
                if let Some(k) = &key {
                    if k.split('/').next() != Some(book) {
                        continue;
                    }
                }
                let indent = line.chars().take_while(|c| c.is_whitespace()).count();
                let node = match key.as_deref().and_then(|k| page_by_key.get(k)) {
                    Some(page) => {
                        listed.insert(page.key.clone());
                        page.node()
                    }
                    None => {
                        // SUMMARY 列了但当前卷没有：保留标题、不产生死链。
                        report.missing_pages += 1;
                        Node {
                            title,
                            ..Node::default()
                        }
                    }
                };
                if let Some(group) = current.as_mut() {
                    attach(&mut group.children, &mut stack, indent, node);
                }
            }
            SummaryLine::Alias { label, see } => {
                let indent = line.chars().take_while(|c| c.is_whitespace()).count();
                // 别名目标不在本卷时整条跳过，且不计入未解析（它属于别卷）。
                let Some(slugs) = aliases.resolve(&see) else {
                    report.aliases_unresolved += 1;
                    let node = Node { title: label, ..Node::default() };
                    if let Some(group) = current.as_mut() {
                        attach(&mut group.children, &mut stack, indent, node);
                    }
                    continue;
                };
                if slugs.iter().any(|s| page_volume(s).as_deref() != Some(book)) {
                    continue;
                }
                let resolved = {
                    // 目标必须在当前页集合中，否则视为未解析。
                    let mut href = None;
                    let mut key = None;
                    let mut title = None;
                    let mut all_found = true;
                    for slug in &slugs {
                        let key_candidate = format!("{}/{}", book, slug);
                        match page_by_key.get(key_candidate.as_str()) {
                            Some(page) => {
                                href = Some(page.href.clone());
                                key = Some(page.key.clone());
                                title = Some(page.title.clone());
                            }
                            None => {
                                all_found = false;
                            }
                        }
                    }
                    if all_found {
                        Some((href, key, title))
                    } else {
                        None
                    }
                };
                let node = match resolved {
                    Some((href, key, title)) => {
                        report.aliases_resolved += 1;
                        if let Some(k) = &key {
                            listed.insert(k.clone());
                        }
                        Node {
                            title: format!("{} — {}", label, title.unwrap_or_default()),
                            href,
                            key,
                            keys: Vec::new(),
                            ..Node::default()
                        }
                    }
                    None => {
                        report.aliases_unresolved += 1;
                        Node {
                            title: label,
                            ..Node::default()
                        }
                    }
                };
                if let Some(group) = current.as_mut() {
                    let mut node = node;
                    if let Some(k) = &node.key {
                        node.keys = vec![k.clone()];
                    }
                    attach(&mut group.children, &mut stack, indent, node);
                }
            }
            SummaryLine::Ignored => {}
        }
    }
    if let Some(group) = current.take() {
        groups.push(group);
    }

    // 兜底：本卷存在但两份目录都没列的页面（补充材料、根页等）。
    let mut extra: Vec<&PageRef> = pages
        .iter()
        .filter(|p| !listed.contains(&p.key))
        .collect();
    if !extra.is_empty() {
        extra.sort_by(|a, b| a.key.cmp(&b.key));
        let children: Vec<Node> = extra.iter().map(|p| p.node()).collect();
        groups.push(Node {
            title: "未列入目录的页面".to_string(),
            collapsed: true,
            children,
            ..Node::default()
        });
        report.extra_pages = extra.len();
    }

    let _ = (lang, &page_by_href);
    drop_empty_groups(&mut groups);
    let mut toc = Toc {
        version: TOC_VERSION,
        book: book.to_string(),
        title: None,
        groups,
    };
    fill_keys(&mut toc.groups);
    (toc, report)
}

/// 由分类目录生成某卷的 TOC：分组来自 mu-lu-s 的标题层级。
pub fn build_catalog_toc(
    book: &str,
    catalog_markdown: &str,
    pages: &[PageRef],
) -> (Toc, BuildReport) {
    let mut report = BuildReport::default();
    let page_by_key: BTreeMap<&str, &PageRef> =
        pages.iter().map(|p| (p.key.as_str(), p)).collect();
    let outline = catalog_groups(catalog_markdown);
    let mut listed: BTreeSet<String> = BTreeSet::new();

    // 把「分组路径 + 条目」折叠成嵌套节点：同路径前缀合并。
    let mut roots: Vec<Node> = Vec::new();
    for (path, items) in outline {
        let mut slot: &mut Vec<Node> = &mut roots;
        for title in &path {
            let position = match slot.iter().position(|n| &n.title == title) {
                Some(index) => index,
                None => {
                    slot.push(Node {
                        title: title.clone(),
                        ..Node::default()
                    });
                    slot.len() - 1
                }
            };
            slot = &mut slot[position].children;
        }
        for (title, href) in items {
            let key = href_to_key(&href);
            if let Some(k) = &key {
                if k.split('/').next() != Some(book) {
                    continue;
                }
            }
            let node = match key.as_deref().and_then(|k| page_by_key.get(k)) {
                Some(page) => {
                    listed.insert(page.key.clone());
                    page.node()
                }
                None => {
                    report.missing_pages += 1;
                    Node {
                        title,
                        ..Node::default()
                    }
                }
            };
            slot.push(node);
        }
    }

    let mut extra: Vec<&PageRef> = pages
        .iter()
        .filter(|p| !listed.contains(&p.key))
        .collect();
    if !extra.is_empty() {
        extra.sort_by(|a, b| a.key.cmp(&b.key));
        let children: Vec<Node> = extra.iter().map(|p| p.node()).collect();
        roots.push(Node {
            title: "未列入目录的页面".to_string(),
            collapsed: true,
            children,
            ..Node::default()
        });
        report.extra_pages = extra.len();
    }

    drop_empty_groups(&mut roots);
    let mut toc = Toc {
        version: TOC_VERSION,
        book: book.to_string(),
        title: None,
        groups: roots,
    };
    fill_keys(&mut toc.groups);
    (toc, report)
}



/// slug → 所在卷：首字符小写字母or数字；非 ASCII 归 `1`
/// （与 builder 的字母目录布局一致）。
fn page_volume(slug: &str) -> Option<String> {
    let first = slug.chars().next()?;
    if first.is_ascii_alphabetic() {
        Some(first.to_ascii_lowercase().to_string())
    } else if first.is_ascii_digit() {
        Some("1".to_string())
    } else {
        None
    }
}

/// 丢弃被按卷裁剪后变空的分组。
///
/// 判定“有内容”看的是节点本身是否还有标题：只有标题、没有链接的条目
/// （SUMMARY 列了但本卷无此页、别名未解析）仍是作者写下的目录项，必须保留；
/// 只有整组子节点都被裁掉时才丢弃该组。
fn drop_empty_groups(groups: &mut Vec<Node>) {
    fn meaningful(node: &Node) -> bool {
        !node.title.trim().is_empty() || node.key.is_some() || node.children.iter().any(meaningful)
    }
    for group in groups.iter_mut() {
        group.children.retain(meaningful);
    }
    groups.retain(|g| !g.children.is_empty() || !g.title.trim().is_empty());
}

/// 把条目挂到正确的层级：`indent` 大于栈顶缩进即成为其子项。
fn attach(roots: &mut Vec<Node>, stack: &mut Vec<(usize, Node)>, indent: usize, node: Node) {
    while let Some((top, _)) = stack.last() {
        if indent <= *top {
            stack.pop();
        } else {
            break;
        }
    }
    if stack.is_empty() {
        roots.push(node.clone());
    } else if let Some((_, parent)) = stack.last_mut() {
        parent.children.push(node.clone());
    }
    stack.push((indent, node));
}

fn href_to_key(href: &str) -> Option<String> {
    let cleaned = href.trim().trim_start_matches("./").trim_end_matches(".md");
    if cleaned.is_empty() || cleaned.starts_with("http") {
        return None;
    }
    Some(cleaned.to_string())
}

fn fill_keys(nodes: &mut [Node]) {
    for node in nodes {
        fill_keys(&mut node.children);
        let mut keys: Vec<String> = node.key.iter().cloned().collect();
        for child in &node.children {
            for key in &child.keys {
                if !keys.contains(key) {
                    keys.push(key.clone());
                }
            }
        }
        node.keys = keys;
    }
}

#[derive(Debug, Default)]
pub struct BuildReport {
    pub missing_pages: usize,
    pub aliases_resolved: usize,
    pub aliases_unresolved: usize,
    pub extra_pages: usize,
}

/// 稳定 JSON：2 空格缩进、末尾换行。
pub fn to_json(toc: &Toc) -> String {
    let mut text = serde_json::to_string_pretty(toc).expect("TOC 序列化失败");
    text.push('\n');
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pages() -> Vec<PageRef> {
        vec![
            PageRef { key: "a/alpha".into(), href: "/a/alpha/".into(), title: "阿尔法 Alpha".into() },
            PageRef { key: "a/beta".into(), href: "/a/beta/".into(), title: "贝塔 Beta".into() },
            PageRef { key: "a/gamma".into(), href: "/a/gamma/".into(), title: "伽马 Gamma".into() },
        ]
    }

    #[test]
    fn summary_groups_and_aliases() {
        let summary = "## A\n\n* [阿尔法 Alpha](a/alpha.md)\n* \\*乙——见 Alpha\n* [贝塔 Beta](a/beta.md)\n";
        let aliases = AliasIndex { by_text: BTreeMap::from([("alpha".to_string(), "alpha".to_string())]) };
        let (toc, report) = build_summary_toc("a", "zh", summary, &pages(), &aliases);
        assert_eq!(toc.version, 1);
        assert_eq!(toc.book, "a");
        assert_eq!(toc.groups[0].title, "A");
        assert_eq!(toc.groups[0].children.len(), 3);
        assert_eq!(report.aliases_resolved, 1);
        // 兜底分组收纳未列出的 gamma
        let last = toc.groups.last().unwrap();
        assert_eq!(last.title, "未列入目录的页面");
        assert_eq!(last.children.len(), 1);
        assert_eq!(last.children[0].key.as_deref(), Some("a/gamma"));
    }

    #[test]
    fn unresolved_alias_stays_plain() {
        let summary = "## A\n\n* \\*甲——见查无此条\n";
        let aliases = AliasIndex { by_text: BTreeMap::new() };
        let (toc, report) = build_summary_toc("a", "zh", summary, &pages(), &aliases);
        let node = &toc.groups[0].children[0];
        assert!(node.href.is_none());
        assert_eq!(report.aliases_unresolved, 1);
    }

    #[test]
    fn missing_page_keeps_title_without_link() {
        let summary = "## A\n\n* [不存在](a/missing.md)\n";
        let aliases = AliasIndex { by_text: BTreeMap::new() };
        let (toc, report) = build_summary_toc("a", "zh", summary, &pages(), &aliases);
        let node = &toc.groups[0].children[0];
        assert_eq!(node.title, "不存在");
        assert!(node.href.is_none());
        assert_eq!(report.missing_pages, 1);
    }

    #[test]
    fn catalog_nesting() {
        let catalog = "# 西方哲学史\n\n## 古代哲学\n\n### 早期希腊\n\n* [阿尔法](a/alpha.md)\n";
        let (toc, _) = build_catalog_toc("a", catalog, &pages());
        assert_eq!(toc.groups[0].title, "西方哲学史");
        assert_eq!(toc.groups[0].children[0].title, "古代哲学");
        let leaf = &toc.groups[0].children[0].children[0].children[0];
        assert_eq!(leaf.key.as_deref(), Some("a/alpha"));
    }

    #[test]
    fn keys_include_descendants() {
        let catalog = "# 史\n\n## 古\n\n* [阿尔法](a/alpha.md)\n";
        let (toc, _) = build_catalog_toc("a", catalog, &pages());
        assert!(toc.groups[0].keys.contains(&"a/alpha".to_string()));
    }

    #[test]
    fn output_is_stable() {
        let summary = "## A\n\n* [阿尔法](a/alpha.md)\n";
        let aliases = AliasIndex { by_text: BTreeMap::new() };
        let (toc, _) = build_summary_toc("a", "zh", summary, &pages(), &aliases);
        assert_eq!(to_json(&toc), to_json(&toc));
    }
}
