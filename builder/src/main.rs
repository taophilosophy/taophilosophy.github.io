//! SEP-CN → Zola 内容构建器。
//!
//! 只读内容仓（docs 子模块）的 zh/、en/、baseline/entries.json、README.md、
//! zh/SUMMARY.md，把页面写入 Zola 的 content/ 目录：
//! - 注入 TOML front matter：title/template/weight/[extra].lang/source/[extra.version]
//! - 相对 .md 链接改写为 Zola 的 @/ 形式；^{...}/_{...} 转 <sup>/<sub>
//! - zh 侧按 SUMMARY 顺序赋 weight；en 侧按标题排序
//! - README.md → _index.md；生成每个目录的 section _index.md
//! - 硬链接 en/assets、zh/assets 到 content 下（图片相对路径 ../assets 可解析）
//!
//! 源文件不改；content/ 是构建产物。

use serde::Deserialize;
use std::collections::{BTreeSet, HashMap};
use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Deserialize)]
struct Entry {
    slug: String,
    #[serde(default)]
    zh_doc: Option<String>,
    #[serde(default)]
    source_url: String,
    #[serde(default)]
    archive_edition: Option<String>,
    #[serde(default)]
    authors: Option<Vec<String>>,
    #[serde(default)]
    pubinfo: Option<PubInfo>,
    #[serde(default)]
    yuanwen: Option<Yuanwen>,
    #[serde(default)]
    files: Option<Vec<File>>,
}

#[derive(Deserialize)]
struct PubInfo {
    #[serde(default)]
    first_published: Option<String>,
    #[serde(default)]
    substantive_revision: Option<String>,
}

#[derive(Deserialize)]
struct Yuanwen {
    #[serde(default)]
    md: Option<String>,
}

#[derive(Deserialize)]
struct File {
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    sha256: Option<String>,
}

#[derive(Clone, Default)]
struct Version {
    source_url: String,
    edition: String,
    first_published: String,
    substantive_revision: String,
    sha256: String,
}

#[derive(Default)]
struct Stats {
    pages: usize,
    sections: usize,
    md_links: usize,
    rewritten: usize,
    unresolved: usize,
    sup: usize,
    sub: usize,
    bytes_in: u64,
}

struct Counts {
    md_links: usize,
    rewritten: usize,
    unresolved: usize,
    sup: usize,
    sub: usize,
}

fn main() {
    let mut docs = PathBuf::from("docs");
    let mut out = PathBuf::from("content");
    let mut static_dir = PathBuf::from("static");
    let mut it = env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--docs" => docs = it.next().expect("--docs 缺参数").into(),
            "--out" => out = it.next().expect("--out 缺参数").into(),
            "--static" => static_dir = it.next().expect("--static 缺参数").into(),
            "-h" | "--help" => {
                println!("用法: sep-site-builder --docs <内容仓> --out <content 目录>");
                return;
            }
            other => {
                eprintln!("未知参数: {other}");
                std::process::exit(2);
            }
        }
    }
    if let Err(e) = run(&docs, &out, &static_dir) {
        eprintln!("builder: {e}");
        std::process::exit(1);
    }
}

fn run(docs: &Path, out: &Path, static_dir: &Path) -> Result<(), String> {
    if !docs.join("zh").is_dir() || !docs.join("en").is_dir() {
        return Err(format!("{} 下找不到 zh/ 或 en/", docs.display()));
    }
    if out.exists() {
        fs::remove_dir_all(out).map_err(|e| format!("清理 {} 失败: {e}", out.display()))?;
    }
    if static_dir.exists() {
        fs::remove_dir_all(static_dir).map_err(|e| format!("清理 {} 失败: {e}", static_dir.display()))?;
    }
    fs::create_dir_all(out).map_err(|e| e.to_string())?;

    let versions = load_versions(docs)?;
    let summary = load_summary(&docs.join("zh").join("SUMMARY.md"));

    write_homepage(docs, out)?;

    let mut stats = Stats::default();
    let mut dirs: BTreeSet<String> = BTreeSet::new();
    let mut index_dirs: BTreeSet<String> = BTreeSet::new();

    stage_lang(docs, out, "zh", &summary, &versions, &mut dirs, &mut index_dirs, &mut stats)?;
    stage_lang(docs, out, "en", &summary, &versions, &mut dirs, &mut index_dirs, &mut stats)?;

    write_sections(out, &dirs, &index_dirs, &summary)?;
    stats.sections = dirs.len() + 2;

    hardlink_assets(docs, static_dir)?;

    println!("pages={}", stats.pages);
    println!("sections={}", stats.sections);
    println!("bytes_in={}", stats.bytes_in);
    println!("md_links={}", stats.md_links);
    println!("rewritten={}", stats.rewritten);
    println!("unresolved={}", stats.unresolved);
    println!("sup={}", stats.sup);
    println!("sub={}", stats.sub);
    Ok(())
}

fn load_versions(docs: &Path) -> Result<HashMap<String, Version>, String> {
    let path = docs.join("baseline").join("entries.json");
    let raw = fs::read_to_string(&path).map_err(|e| format!("读 {} 失败: {e}", path.display()))?;
    let root: serde_json::Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let entries = root.get("entries").and_then(|v| v.as_array()).ok_or("entries.json 缺 entries 数组")?;

    let mut map = HashMap::new();
    for e in entries {
        let entry: Entry = serde_json::from_value(e.clone()).map_err(|e| e.to_string())?;
        let sha = entry
            .files
            .as_ref()
            .and_then(|f| f.iter().find(|x| x.kind.as_deref() == Some("main")))
            .and_then(|x| x.sha256.clone())
            .unwrap_or_default();
        let ver = Version {
            source_url: entry.source_url,
            edition: entry.archive_edition.unwrap_or_default(),
            first_published: entry
                .pubinfo
                .as_ref()
                .and_then(|p| p.first_published.clone())
                .unwrap_or_default(),
            substantive_revision: entry
                .pubinfo
                .as_ref()
                .and_then(|p| p.substantive_revision.clone())
                .unwrap_or_default(),
            sha256: sha,
        };
        if let Some(doc) = entry.zh_doc {
            map.insert(normalize_path(&doc), ver.clone());
        }
        if let Some(md) = entry.yuanwen.as_ref().and_then(|y| y.md.clone()) {
            map.insert(normalize_path(&md), ver);
        }
    }
    Ok(map)
}

fn normalize_path(p: &str) -> String {
    p.replace('\\', "/").trim_start_matches("./").to_string()
}

/// SUMMARY 解析：href → (weight, title)。weight 按全文出现序单调递增，
/// 保证每个 section 内按 SUMMARY 顺序排列；title 用于目录与页面标题回退。
struct Summary {
    weight: HashMap<String, u64>,
    title: HashMap<String, String>,
    group_title: HashMap<String, String>,
}

fn load_summary(path: &Path) -> Summary {
    let mut out = Summary {
        weight: HashMap::new(),
        title: HashMap::new(),
        group_title: HashMap::new(),
    };
    if !path.exists() {
        return out;
    }
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(_) => return out,
    };
    let mut counter: u64 = 0;
    let mut group = String::new();
    for line in text.lines() {
        if let Some(g) = line.strip_prefix("## ") {
            group = g.trim().to_string();
            continue;
        }
        let m = parse_bullet(line);
        let Some((title, href)) = m else {
            continue;
        };
        let href = href.trim_start_matches("./");
        if href == "../README.md" {
            continue; // 首页
        }
        let key = format!("zh/{}", normalize_path(href));
        out.weight.entry(key.clone()).or_insert_with(|| {
            let w = counter;
            counter += 1;
            w
        });
        out.title.entry(key).or_insert(title);
        if !group.is_empty() {
            out.group_title.entry(group.clone()).or_insert_with(|| group.clone());
        }
    }
    out
}

/// 解析 `* [title](href)`；`* \*...`（别名/占位母行）返回 None。
fn parse_bullet(line: &str) -> Option<(String, String)> {
    let trimmed = line.trim();
    let body = trimmed.strip_prefix('*')?.trim_start();
    if body.starts_with("\\*") {
        return None;
    }
    let rest = body.strip_prefix('[')?;
    let close = rest.find("](")?;
    let title = rest[..close].to_string();
    let after = &rest[close + 2..];
    let end = after.find(')')?;
    let href = after[..end].to_string();
    Some((title, href))
}

fn write_homepage(docs: &Path, out: &Path) -> Result<(), String> {
    let src = docs.join("README.md");
    let raw = fs::read_to_string(&src).map_err(|e| e.to_string())?;
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    let (_, body) = split_front_matter(raw);
    let (body, _counts) = transform(body, "README.md", docs);
    let title = first_h1(&body).unwrap_or_else(|| "斯坦福哲学百科全书简体中文版".to_string());
    let mut s = String::new();
    s.push_str("+++\n");
    s.push_str(&format!("title = {}\n", toml_string(&title)));
    s.push_str("template = \"index.html\"\n");
    s.push_str("+++\n\n");
    s.push_str(&body);
    if !body.ends_with('\n') {
        s.push('\n');
    }
    fs::write(out.join("_index.md"), s).map_err(|e| e.to_string())
}

fn stage_lang(
    docs: &Path,
    out: &Path,
    lang: &str,
    summary: &Summary,
    versions: &HashMap<String, Version>,
    dirs: &mut BTreeSet<String>,
    index_dirs: &mut BTreeSet<String>,
    stats: &mut Stats,
) -> Result<(), String> {
    let root = docs.join(lang);
    if !root.is_dir() {
        return Ok(());
    }
    let out_lang = out.join(lang);
    fs::create_dir_all(&out_lang).map_err(|e| e.to_string())?;
    walk_dir(&root, &root, docs, out, lang, summary, versions, dirs, index_dirs, stats)
}

#[allow(clippy::too_many_arguments)]
fn walk_dir(
    dir: &Path,
    root: &Path,
    docs: &Path,
    out: &Path,
    lang: &str,
    summary: &Summary,
    versions: &HashMap<String, Version>,
    dirs: &mut BTreeSet<String>,
    index_dirs: &mut BTreeSet<String>,
    stats: &mut Stats,
) -> Result<(), String> {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .collect();
    entries.sort_by_key(|e| e.file_name());

    for entry in entries {
        let path = entry.path();
        let ft = entry.file_type().map_err(|e| e.to_string())?;
        if ft.is_dir() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name == "assets" {
                continue;
            }
            walk_dir(&path, root, docs, out, lang, summary, versions, dirs, index_dirs, stats)?;
            continue;
        }
        if path.extension().and_then(|s| s.to_str()) != Some("md") {
            continue;
        }
        let rel = match path.strip_prefix(root) {
            Ok(r) => r.to_path_buf(),
            Err(_) => continue,
        };
        let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if name.starts_with("SUMMARY") {
            continue;
        }
        let full_rel = format!("{}/{}", lang, rel.to_string_lossy().replace('\\', "/"));

        let is_readme = name == "README.md" || name == "index.md";
        if is_readme {
            let parent = rel.parent().unwrap_or(Path::new(""));
            if !parent.as_os_str().is_empty() {
                index_dirs.insert(format!("{lang}/{}", parent.to_string_lossy().replace('\\', "/")));
            }
        }
        let staged_rel = if is_readme {
            let parent = rel.parent().unwrap_or(Path::new(""));
            parent.join("_index.md")
        } else {
            rel.clone()
        };

        // 登记父目录（用于生成 section _index.md）
        if let Some(parent) = staged_rel.parent() {
            if !parent.as_os_str().is_empty() {
                let parent_str = parent.to_string_lossy().replace('\\', "/");
                if parent_str != lang {
                    dirs.insert(format!("{lang}/{parent_str}"));
                }
            }
        }

        let raw = fs::read_to_string(&path).map_err(|e| format!("{full_rel}: {e}"))?;
        let raw = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
        stats.bytes_in += raw.len() as u64;
        let (fm_title, body) = split_front_matter(raw);

        let summary_title = summary.title.get(&normalize_path(&full_rel)).cloned();
        let title = fm_title
            .filter(|t| !t.trim().is_empty())
            .or_else(|| summary_title.clone())
            .unwrap_or_else(|| first_h1(body).unwrap_or_else(|| stem(&path)));

        let weight = summary.weight.get(&normalize_path(&full_rel)).copied();
        let ver = versions.get(&normalize_path(&full_rel)).cloned();

        let (body_out, counts) = transform(body, &full_rel, docs);

        let mut s = String::with_capacity(body_out.len() + 320);
        s.push_str("+++\n");
        s.push_str(&format!("title = {}\n", toml_string(&title)));
        if is_readme {
            s.push_str("template = \"section.html\"\nsort_by = \"title\"\n");
        } else {
            s.push_str("template = \"page.html\"\n");
            if lang == "zh" {
                let w = weight.unwrap_or(1_000_000);
                s.push_str(&format!("weight = {w}\n"));
            }
        }
        s.push_str("\n[extra]\n");
        s.push_str(&format!("lang = {}\n", toml_string(lang)));
        s.push_str(&format!("source = {}\n", toml_string(&full_rel)));
        if let Some(v) = &ver {
            if !v.source_url.is_empty() || !v.sha256.is_empty() {
                s.push_str("\n[extra.version]\n");
                s.push_str(&format!("source_url = {}\n", toml_string(&v.source_url)));
                s.push_str(&format!("edition = {}\n", toml_string(&v.edition)));
                s.push_str(&format!("first_published = {}\n", toml_string(&v.first_published)));
                s.push_str(&format!("substantive_revision = {}\n", toml_string(&v.substantive_revision)));
                s.push_str(&format!("sha256 = {}\n", toml_string(&v.sha256)));
            }
        }
        s.push_str("+++\n\n");
        s.push_str(&body_out);
        if !body_out.ends_with('\n') {
            s.push('\n');
        }

        let dest = out.join(lang).join(&staged_rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&dest, s).map_err(|e| format!("{full_rel}: {e}"))?;
        if is_readme {
            // section index 另行统一生成时会被覆盖；这里仅写入 en 落地页内容
        } else {
            stats.pages += 1;
        }
        stats.md_links += counts.md_links;
        stats.rewritten += counts.rewritten;
        stats.unresolved += counts.unresolved;
        stats.sup += counts.sup;
        stats.sub += counts.sub;
    }
    Ok(())
}

fn write_sections(out: &Path, dirs: &BTreeSet<String>, index_dirs: &BTreeSet<String>, summary: &Summary) -> Result<(), String> {
    // 顶层 zh / en（若已由 README/index.md 映射则跳过）
    for lang in ["zh", "en"] {
        if index_dirs.contains(lang) {
            continue;
        }
        let title = if lang == "zh" { "中文" } else { "English" };
        let body = format!(
            "+++\ntitle = \"{title}\"\ntemplate = \"section.html\"\nsort_by = \"title\"\n+++\n"
        );
        fs::write(out.join(lang).join("_index.md"), body).map_err(|e| e.to_string())?;
    }
    // 各级目录 section
    for dir in dirs {
        if index_dirs.contains(dir) {
            continue;
        }
        let last = dir.rsplit('/').next().unwrap_or(dir);
        let mut title = last.to_string();
        if last.len() == 1 && last.chars().all(|c| c.is_ascii_alphabetic()) {
            title = last.to_uppercase();
        } else if let Some(g) = summary.group_title.get(last) {
            title = g.clone();
        }
        let sort = if dir.starts_with("zh/") { "weight" } else { "title" };
        let body = format!(
            "+++\ntitle = \"{}\"\ntemplate = \"section.html\"\nsort_by = \"{sort}\"\n+++\n",
            title.replace('"', "\\\"")
        );
        fs::write(out.join(dir).join("_index.md"), body).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn hardlink_assets(docs: &Path, static_dir: &Path) -> Result<(), String> {
    // 公开静态物：favicon、logo、mathjax
    let public = docs.join("public");
    if public.is_dir() {
        fs::create_dir_all(static_dir).map_err(|e| e.to_string())?;
        copy_dir(&public, static_dir)?;
    }
    // 词条图片：/en/assets/... 与 /zh/assets/...
    for lang in ["en", "zh"] {
        let src = docs.join(lang).join("assets");
        if src.is_dir() {
            let dst = static_dir.join(lang).join("assets");
            fs::create_dir_all(&dst).map_err(|e| e.to_string())?;
            copy_dir(&src, &dst)?;
        }
    }
    Ok(())
}

fn copy_dir(src: &Path, dst: &Path) -> Result<(), String> {
    let mut entries: Vec<_> = fs::read_dir(src).map_err(|e| e.to_string())?.filter_map(|e| e.ok()).collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let s = entry.path();
        let d = dst.join(entry.file_name());
        if entry.file_type().map_err(|e| e.to_string())?.is_dir() {
            fs::create_dir_all(&d).map_err(|e| e.to_string())?;
            copy_dir(&s, &d)?;
        } else {
            // 硬链接失败则复制
            if fs::hard_link(&s, &d).is_err() {
                fs::copy(&s, &d).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}

fn split_front_matter(raw: &str) -> (Option<String>, &str) {
    if !raw.starts_with("---") {
        return (None, raw);
    }
    if let Some(pos) = raw[3..].find("\n---") {
        let fm = &raw[3..3 + pos];
        let after = &raw[3 + pos + 4..];
        let after = after.strip_prefix('\n').unwrap_or(after);
        let title = fm.lines().find_map(|line| {
            let line = line.trim();
            line.strip_prefix("title:")
                .map(|v| v.trim().trim_matches('"').trim_matches('\'').to_string())
        });
        (title, after)
    } else {
        (None, raw)
    }
}

fn first_h1(body: &str) -> Option<String> {
    body.lines().find_map(|line| {
        line.strip_prefix("# ").map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
    })
}

fn stem(path: &Path) -> String {
    path.file_stem().and_then(|s| s.to_str()).unwrap_or("untitled").to_string()
}

fn toml_string(s: &str) -> String {
    let mut out = String::from("\"");
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn transform(body: &str, full_rel: &str, repo: &Path) -> (String, Counts) {
    let mut counts = Counts { md_links: 0, rewritten: 0, unresolved: 0, sup: 0, sub: 0 };
    let mut out = String::with_capacity(body.len() + 128);
    let mut in_fence = false;
    let mut fence_marker = String::new();

    for line in body.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            let marker = &trimmed[..3];
            if !in_fence {
                in_fence = true;
                fence_marker = marker.to_string();
            } else if marker == fence_marker {
                in_fence = false;
            }
            out.push_str(line);
            continue;
        }
        if in_fence {
            out.push_str(line);
            continue;
        }
        for (idx, segment) in line.split('`').enumerate() {
            if idx > 0 {
                out.push('`');
            }
            if idx % 2 == 0 {
                out.push_str(&transform_segment(segment, full_rel, repo, &mut counts));
            } else {
                out.push_str(segment);
            }
        }
    }
    (out, counts)
}

fn transform_segment(seg: &str, full_rel: &str, repo: &Path, counts: &mut Counts) -> String {
    let mut out = String::with_capacity(seg.len() + 32);
    let mut i = 0;
    while i < seg.len() {
        let rest = &seg[i..];
        let next_sup = rest.find("^{").map(|p| (p, 0u8));
        let next_sub = rest.find("_{").map(|p| (p, 1u8));
        let next_link = rest.find("](").map(|p| (p, 2u8));
        let next = [next_sup, next_sub, next_link].into_iter().flatten().min_by_key(|(p, k)| (*p, *k));
        let Some((offset, kind)) = next else {
            out.push_str(rest);
            break;
        };
        let abs = i + offset;
        out.push_str(&seg[i..abs]);

        if kind == 0 || kind == 1 {
            let escaped = abs > 0 && seg.as_bytes()[abs - 1] == b'\\';
            if escaped {
                out.push_str(&seg[abs..abs + 2]);
                i = abs + 2;
                continue;
            }
            if let Some(end) = seg[abs + 2..].find('}') {
                let inner = &seg[abs + 2..abs + 2 + end];
                if kind == 0 {
                    out.push_str("<sup>");
                    out.push_str(inner);
                    out.push_str("</sup>");
                    counts.sup += 1;
                } else {
                    out.push_str("<sub>");
                    out.push_str(inner);
                    out.push_str("</sub>");
                    counts.sub += 1;
                }
                i = abs + 2 + end + 1;
            } else {
                out.push_str(&seg[abs..abs + 2]);
                i = abs + 2;
            }
            continue;
        }

        if let Some(close) = seg[abs + 2..].find(')') {
            let inside = &seg[abs + 2..abs + 2 + close];
            let (target, suffix) = split_target(inside);
            let is_md = target.ends_with(".md") || target.contains(".md#");
            if is_md {
                counts.md_links += 1;
                if let Some(new_target) = resolve_link(target, full_rel, repo) {
                    out.push_str("](");
                    out.push_str(&new_target);
                    out.push_str(suffix);
                    out.push(')');
                    counts.rewritten += 1;
                    i = abs + 2 + close + 1;
                    continue;
                }
                counts.unresolved += 1;
            }
            out.push_str(&seg[abs..abs + 2 + close + 1]);
            i = abs + 2 + close + 1;
        } else {
            out.push_str(&seg[abs..abs + 2]);
            i = abs + 2;
        }
    }
    out
}

fn split_target(inside: &str) -> (&str, &str) {
    let inside = inside.trim();
    inside
        .strip_prefix('<')
        .and_then(|s| s.split_once('>'))
        .unwrap_or_else(|| {
            let end = inside.find(char::is_whitespace).unwrap_or(inside.len());
            (&inside[..end], &inside[end..])
        })
}

fn resolve_link(target: &str, full_rel: &str, repo: &Path) -> Option<String> {
    let (path_part, anchor) = match target.split_once('#') {
        Some((p, a)) => (p, Some(a)),
        None => (target, None),
    };
    if path_part.is_empty()
        || path_part.starts_with('/')
        || path_part.contains("://")
        || path_part.starts_with("mailto:")
        || path_part.starts_with('#')
    {
        return None;
    }
    if !path_part.ends_with(".md") {
        return None;
    }
    let base = Path::new(full_rel).parent().unwrap_or(Path::new(""));
    let joined = base.join(path_part);
    let normalized = normalize(&joined)?;
    if !(normalized.starts_with("en/") || normalized.starts_with("zh/")) {
        return None;
    }
    if normalized.ends_with("/SUMMARY.md") || normalized.ends_with("/SUMMARY-en.md") {
        return None;
    }
    if !repo.join(&normalized).is_file() {
        return None;
    }
    let normalized = if normalized.ends_with("/README.md") {
        normalized.replace("/README.md", "/_index.md")
    } else {
        normalized
    };
    let mut out = format!("@/{normalized}");
    if let Some(anchor) = anchor {
        out.push('#');
        out.push_str(anchor);
    }
    Some(out)
}

fn normalize(path: &Path) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(s) => parts.push(s.to_string_lossy().into_owned()),
            Component::ParentDir => {
                parts.pop()?;
            }
            Component::CurDir => {}
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}
