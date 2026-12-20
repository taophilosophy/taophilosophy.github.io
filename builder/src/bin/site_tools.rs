//! 站点产物工具（Rust）：`eager-first-image`／`metrics`／`linkcheck`。
//!
//! 由壳仓 `tools/{eager_first_image,metrics,linkcheck}.py` 迁移而来（2026-12-14，
//! 用户批准：生产部署链去 Python）。行为以 Python 版为 oracle 逐项对拍：
//! - eager-first-image：每页正文第一张图的 `loading=lazy` 改为 `eager`（幂等）；
//! - metrics：产物体积指标、预算门与 `public/metrics.json`；
//! - linkcheck：渲染后 HTML 的站内链接与锚点检查（`zola check` 不覆盖的部分）。
//!
//! 用法：
//! ```text
//! sep-site-tools eager-first-image <public-dir>
//! sep-site-tools metrics [--public public] [--theme themes/zola-sep]
//! sep-site-tools linkcheck [public-dir] [--ignore tools/linkcheck-ignore.txt]
//! ```

use flate2::write::GzEncoder;
use flate2::Compression;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use url::Url;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("eager-first-image") => cmd_eager_first_image(&args[1..]),
        Some("metrics") => cmd_metrics(&args[1..]),
        Some("linkcheck") => cmd_linkcheck(&args[1..]),
        Some(other) => {
            eprintln!("未知子命令: {other}");
            usage()
        }
        None => usage(),
    }
}

fn usage() -> ExitCode {
    eprintln!(
        "usage:\n  sep-site-tools eager-first-image <public-dir>\n  \
         sep-site-tools metrics [--public public] [--theme themes/zola-sep]\n  \
         sep-site-tools linkcheck [public-dir] [--ignore tools/linkcheck-ignore.txt]"
    );
    ExitCode::from(2)
}

// ---------------------------------------------------------------------------
// eager-first-image
// ---------------------------------------------------------------------------

/// 把每页正文（`data-pagefind-body` 之后）第一张图片的 `loading=lazy` 改为 eager。
///
/// Chrome DevTools 的 LazyLoadImageIssue 会在“首屏图片带 loading=lazy”时告警。
/// 幂等：第二次运行时第一张图片已无 lazy 标记。
fn fix_page(html: &str) -> String {
    let Some(body) = html.find("data-pagefind-body") else {
        return html.to_string();
    };
    let Some((start, end)) = find_img_tag(html, body) else {
        return html.to_string();
    };
    let tag = &html[start..end];
    if !tag.contains("loading=lazy") && !tag.contains("loading=\"lazy\"") {
        return html.to_string();
    }
    let new_tag = tag
        .replace("loading=lazy", "loading=eager")
        .replace("loading=\"lazy\"", "loading=\"eager\"");
    format!("{}{}{}", &html[..start], new_tag, &html[end..])
}

/// 找到 `from` 之后第一个 `<img ...>`（ASCII 大小写不敏感，`img` 后须是词边界）。
fn find_img_tag(s: &str, from: usize) -> Option<(usize, usize)> {
    let b = s.as_bytes();
    let mut i = from;
    while i + 3 < b.len() {
        if b[i] == b'<'
            && b[i + 1].eq_ignore_ascii_case(&b'i')
            && b[i + 2].eq_ignore_ascii_case(&b'm')
            && b[i + 3].eq_ignore_ascii_case(&b'g')
        {
            let after = i + 4;
            let boundary = after >= b.len() || !is_word_byte(b[after]);
            if boundary {
                let gt = b[after..].iter().position(|&c| c == b'>')?;
                return Some((i, after + gt + 1));
            }
        }
        i += 1;
    }
    None
}

/// 与 Python `\b` 的 Unicode 默认语义对齐：ASCII 字母数字、下划线与所有非 ASCII 字节都算词字符。
fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80
}

fn cmd_eager_first_image(args: &[String]) -> ExitCode {
    if args.len() != 1 {
        eprintln!("usage: sep-site-tools eager-first-image <public-dir>");
        return ExitCode::from(2);
    }
    let root = Path::new(&args[0]);
    if !root.is_dir() {
        eprintln!("目录不存在: {}", root.display());
        return ExitCode::from(2);
    }
    let mut htmls = Vec::new();
    if let Err(e) = collect_by_extension(root, "html", &mut htmls) {
        eprintln!("{e}");
        return ExitCode::FAILURE;
    }
    let mut changed = 0usize;
    for path in htmls {
        if path
            .components()
            .any(|c| c.as_os_str().to_string_lossy() == "pagefind")
        {
            continue;
        }
        let text = match fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("读取失败 {}: {e}", path.display());
                return ExitCode::FAILURE;
            }
        };
        let fixed = fix_page(&text);
        if fixed != text {
            if let Err(e) = fs::write(&path, fixed.as_bytes()) {
                eprintln!("写入失败 {}: {e}", path.display());
                return ExitCode::FAILURE;
            }
            changed += 1;
        }
    }
    println!("eager-first-image: {changed} 个页面已更新");
    ExitCode::SUCCESS
}

/// 递归收集指定扩展名的文件（不跟随符号链接目录，顺序不做保证）。
fn collect_by_extension(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("读取目录失败 {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("读取目录项失败 {}: {e}", dir.display()))?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)
            .map_err(|e| format!("stat 失败 {}: {e}", path.display()))?;
        if meta.is_dir() {
            collect_by_extension(&path, ext, out)?;
        } else if meta.is_file()
            && path
                .extension()
                .is_some_and(|e| e == std::ffi::OsStr::new(ext))
        {
            out.push(path);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// metrics
// ---------------------------------------------------------------------------

/// 读取站点预算文件（`[budgets]` 表，`键 = 数值` 行）。
fn load_limits(path: &Path) -> Result<Vec<(String, f64)>, String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("读取预算表失败 {}: {e}", path.display()))?;
    let mut out: Vec<(String, f64)> = Vec::new();
    for line in text.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('[') {
            continue;
        }
        let Some((key, raw)) = trimmed.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let raw = raw.trim();
        let value = raw
            .parse::<f64>()
            .map_err(|e| format!("预算表 {} 的 {key} 不是数值: {e}", path.display()))?;
        out.push((key.to_string(), value));
    }
    Ok(out)
}

#[derive(Clone)]
enum Metric {
    Int(u64),
    Float(f64),
    Str(String),
}

impl Metric {
    fn as_f64(&self) -> f64 {
        match self {
            Metric::Int(v) => *v as f64,
            Metric::Float(v) => *v,
            Metric::Str(_) => 0.0,
        }
    }

    /// Python `repr` 风格：浮点至少带一位小数（0.0 不写成 0）。
    fn render(&self) -> String {
        match self {
            Metric::Int(v) => v.to_string(),
            Metric::Float(v) => render_float(*v),
            Metric::Str(s) => s.clone(),
        }
    }
}

fn render_float(v: f64) -> String {
    let s = format!("{v}");
    if s.contains('.') || s.contains('e') || s.contains('E') {
        s
    } else {
        format!("{s}.0")
    }
}

fn kb(size: u64) -> f64 {
    round1(size as f64 / 1024.0)
}

fn mb(size: u64) -> f64 {
    round1(size as f64 / 1048576.0)
}

/// Python `round(x, 1)`：十进制一位，中点取偶。
fn round1(v: f64) -> f64 {
    (v * 10.0).round_ties_even() / 10.0
}

fn percentile(mut values: Vec<u64>, ratio: f64) -> u64 {
    if values.is_empty() {
        return 0;
    }
    values.sort_unstable();
    let index = ((values.len() as f64 * ratio) as usize).min(values.len() - 1);
    values[index]
}

fn gzip_size(path: &Path) -> Result<u64, String> {
    let data = fs::read(path).map_err(|e| format!("读取失败 {}: {e}", path.display()))?;
    let mut enc = GzEncoder::new(Vec::new(), Compression::best());
    enc.write_all(&data)
        .map_err(|e| format!("gzip 失败 {}: {e}", path.display()))?;
    let out = enc
        .finish()
        .map_err(|e| format!("gzip 失败 {}: {e}", path.display()))?;
    Ok(out.len() as u64)
}

/// 递归遍历全部文件；遇符号链接即报错（产物中出现符号链接属异常）。
fn walk_all(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    walk_inner(root, &mut files)?;
    Ok(files)
}

fn walk_inner(dir: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .map_err(|e| format!("读取目录失败 {}: {e}", dir.display()))?
        .collect::<Result<_, _>>()
        .map_err(|e| format!("读取目录项失败 {}: {e}", dir.display()))?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)
            .map_err(|e| format!("stat 失败 {}: {e}", path.display()))?;
        if meta.file_type().is_symlink() {
            return Err(format!("产物含符号链接: {}", path.display()));
        }
        if meta.is_dir() {
            walk_inner(&path, files)?;
        } else {
            files.push(path);
        }
    }
    Ok(())
}

fn cmd_metrics(args: &[String]) -> ExitCode {
    let mut public = PathBuf::from("public");
    let mut theme = PathBuf::from("themes/zola-sep");
    let mut budg = PathBuf::from("tests/site-budgets.toml");
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--public" if i + 1 < args.len() => {
                public = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--theme" if i + 1 < args.len() => {
                theme = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--budgets" if i + 1 < args.len() => {
                budg = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            other => {
                eprintln!("未知参数: {other}");
                return ExitCode::from(2);
            }
        }
    }
    if !public.is_dir() {
        eprintln!("缺少产物目录: {}", public.display());
        return ExitCode::from(2);
    }
    let limits = match load_limits(&budg) {
        Ok(limits) => limits,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    match metrics_run(&public, &theme, &limits) {
        Ok(ok) => {
            if ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn metrics_run(public: &Path, theme: &Path, limits: &[(String, f64)]) -> Result<bool, String> {
    let files = walk_all(public)?;
    let html: Vec<&PathBuf> = files
        .iter()
        .filter(|p| {
            p.extension()
                .is_some_and(|e| e == std::ffi::OsStr::new("html"))
        })
        .collect();
    if html.is_empty() {
        eprintln!("没有 HTML 产物");
        return Ok(false);
    }

    let total: u64 = files
        .iter()
        .map(|p| fs::metadata(p).map(|m| m.len()).unwrap_or(0))
        .sum();
    let html_total: u64 = html
        .iter()
        .map(|p| fs::metadata(p).map(|m| m.len()).unwrap_or(0))
        .sum();
    let mut en_sizes = Vec::new();
    let mut other_sizes = Vec::new();
    for p in &html {
        let rel = p
            .strip_prefix(public)
            .map_err(|e| format!("路径不在产物目录内 {}: {e}", p.display()))?
            .to_string_lossy()
            .replace('\\', "/");
        let size = fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        if rel.starts_with("en/") {
            en_sizes.push(size);
        } else {
            other_sizes.push(size);
        }
    }
    let max_html = html
        .iter()
        .map(|p| fs::metadata(p).map(|m| m.len()).unwrap_or(0))
        .max()
        .unwrap_or(0);

    // 主题源目录口径（与原 Node 版一致）：CSS/JS/MathJax 从 themes/<theme>/static 统计。
    let theme_static = theme.join("static");
    let css_dir = theme_static.join("css");
    let js_dir = theme_static.join("js");
    let css_files = glob_sorted(&css_dir, "css");
    let js_files = glob_sorted(&js_dir, "js");
    let fonts_css = if css_dir.join("fonts.css").is_file() {
        vec![css_dir.join("fonts.css")]
    } else {
        Vec::new()
    };
    let mathjax_file = theme_static.join("mathjax").join("tex-svg.js");
    let sre_worker = theme_static
        .join("mathjax")
        .join("sre")
        .join("speech-worker.js");
    // MathJax 4 的动态字形分片（自托管）：整包体积计入预算。
    let font_pkg = theme_static
        .join("mathjax")
        .join("fonts")
        .join("mathjax-newcm-font");
    let mut font_files: Vec<PathBuf> = Vec::new();
    if font_pkg.is_dir() {
        for name in ["package.json", "svg.js"] {
            font_files.push(font_pkg.join(name));
        }
        font_files.extend(glob_sorted(&font_pkg.join("svg").join("dynamic"), "js"));
    }
    font_files.retain(|p| p.is_file());

    let sum_gzip = |paths: &[PathBuf]| -> Result<u64, String> {
        let mut total = 0;
        for p in paths {
            total += gzip_size(p)?;
        }
        Ok(total)
    };
    let mathjax_gzip = if mathjax_file.is_file() {
        gzip_size(&mathjax_file)?
    } else {
        0
    };
    let sre_gzip = if sre_worker.is_file() {
        gzip_size(&sre_worker)?
    } else {
        0
    };

    let mut metrics: Vec<(&str, Metric)> = vec![
        ("public_mb", Metric::Float(mb(total))),
        ("html_mb", Metric::Float(mb(html_total))),
        ("html_count", Metric::Int(html.len() as u64)),
        ("en_p95_kb", Metric::Float(kb(percentile(en_sizes, 0.95)))),
        (
            "other_p95_kb",
            Metric::Float(kb(percentile(other_sizes, 0.95))),
        ),
        ("max_html_kb", Metric::Float(kb(max_html))),
        (
            "fonts_css_gzip_kb",
            Metric::Float(kb(sum_gzip(&fonts_css)?)),
        ),
        ("css_gzip_kb", Metric::Float(kb(sum_gzip(&css_files)?))),
        ("js_gzip_kb", Metric::Float(kb(sum_gzip(&js_files)?))),
        ("mathjax_gzip_kb", Metric::Float(kb(mathjax_gzip))),
        (
            "mathjax_fonts_gzip_kb",
            Metric::Float(kb(sum_gzip(&font_files)?)),
        ),
        ("sre_worker_gzip_kb", Metric::Float(kb(sre_gzip))),
    ];

    let theme_toml = theme.join("theme.toml");
    if theme_toml.is_file() {
        let text = fs::read_to_string(&theme_toml)
            .map_err(|e| format!("读取失败 {}: {e}", theme_toml.display()))?;
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("name =") {
                let name = rest.trim().trim_matches('"');
                metrics.push(("theme_name", Metric::Str(name.to_string())));
                break;
            }
        }
    }

    let failures: Vec<String> = limits
        .iter()
        .filter_map(|(key, limit)| {
            let metric = metrics
                .iter()
                .find(|(k, _)| *k == key.as_str())
                .map(|(_, v)| v)?;
            (metric.as_f64() > *limit).then(|| format!("{key}={} 超过 {limit}", metric.render()))
        })
        .collect();

    let json = metrics_json(&metrics);
    fs::write(public.join("metrics.json"), json)
        .map_err(|e| format!("写入 metrics.json 失败: {e}"))?;
    for (key, value) in &metrics {
        println!("{key}={}", value.render());
    }
    if !failures.is_empty() {
        for failure in failures {
            eprintln!("预算超限: {failure}");
        }
        return Ok(false);
    }
    println!("budget=ok");
    Ok(true)
}

/// `dir` 下匹配 `*.<ext>` 的一层文件，按文件名排序。
fn glob_sorted(dir: &Path, ext: &str) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == ext))
        .collect();
    out.sort();
    out
}

/// Python `json.dumps(metrics, ensure_ascii=False, indent=2)` 的等价输出（键序保持插入序）。
fn metrics_json(metrics: &[(&str, Metric)]) -> String {
    let mut out = String::from("{\n");
    for (i, (key, value)) in metrics.iter().enumerate() {
        out.push_str("  ");
        out.push_str(&json_string(key));
        out.push_str(": ");
        match value {
            Metric::Int(v) => out.push_str(&v.to_string()),
            Metric::Float(v) => out.push_str(&render_float(*v)),
            Metric::Str(s) => out.push_str(&json_string(s)),
        }
        if i + 1 != metrics.len() {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("}\n");
    out
}

fn json_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

// ---------------------------------------------------------------------------
// linkcheck
// ---------------------------------------------------------------------------

/// 站内链接检查：校验渲染后 HTML 的 href/src 目标文件与锚点。
///
/// 只查站内链接；外链一律跳过。忽略表格式 `页面路径|原始链接`（`#` 开头为注释）。
fn cmd_linkcheck(args: &[String]) -> ExitCode {
    let mut public = PathBuf::from("public");
    let mut ignore = PathBuf::from("tools/linkcheck-ignore.txt");
    let mut positional = 0;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--ignore" if i + 1 < args.len() => {
                ignore = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            other if !other.starts_with("--") && positional == 0 => {
                public = PathBuf::from(other);
                positional += 1;
                i += 1;
            }
            other => {
                eprintln!("未知参数: {other}");
                return ExitCode::from(2);
            }
        }
    }
    if !public.is_dir() {
        eprintln!("找不到目录: {}", public.display());
        return ExitCode::from(2);
    }
    let root = match fs::canonicalize(&public) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("无法解析目录 {}: {e}", public.display());
            return ExitCode::from(2);
        }
    };
    match linkcheck_run(&root, &ignore) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn linkcheck_run(root: &Path, ignore_path: &Path) -> Result<bool, String> {
    let mut ignored: HashSet<(String, String)> = HashSet::new();
    if ignore_path.is_file() {
        let text = fs::read_to_string(ignore_path)
            .map_err(|e| format!("读取忽略表失败 {}: {e}", ignore_path.display()))?;
        for line in text.lines() {
            let line = line.trim();
            if !line.is_empty() && !line.starts_with('#') {
                if let Some((page, raw)) = line.split_once('|') {
                    ignored.insert((page.trim().to_string(), raw.trim().to_string()));
                }
            }
        }
    }

    let mut pages = Vec::new();
    collect_by_extension(root, "html", &mut pages)?;
    pages.sort();

    let mut id_cache: HashMap<PathBuf, HashSet<String>> = HashMap::new();
    let mut broken: Vec<(String, String, &'static str)> = Vec::new();
    let mut checked = 0usize;

    for page in &pages {
        let page_url = url_of(root, page)?;
        let text =
            fs::read_to_string(page).map_err(|e| format!("读取失败 {}: {e}", page.display()))?;
        for link in attr_values(&text, &["href", "src"]) {
            let raw = link.trim().to_string();
            if raw.is_empty() || raw.starts_with('#') {
                if raw.starts_with('#') && raw.len() > 1 {
                    checked += 1;
                    let frag = percent_decode(&raw[1..]);
                    if !id_cache.contains_key(page) {
                        let ids: HashSet<String> =
                            attr_values(&text, &["id"]).into_iter().collect();
                        id_cache.insert(page.clone(), ids);
                    }
                    let ids = id_cache.get(page).expect("刚插入");
                    if !ids.contains(&frag) {
                        broken.push((page_url.clone(), raw, "锚点不存在"));
                    }
                }
                continue;
            }
            if starts_with_skip_scheme(&raw) || raw.starts_with('?') {
                continue;
            }
            // SEP 站模板图标（Academic Tools 表格里的 symbols/*）不属于词条内容。
            if raw.starts_with("../../symbols/") {
                continue;
            }
            if raw.contains('{') || raw.contains('}') {
                continue;
            }
            checked += 1;
            let (candidates, fragment) = resolve(root, &page_url, &raw);
            let target = candidates.into_iter().find(|c| c.is_file());
            let Some(target) = target else {
                broken.push((page_url.clone(), raw, "目标不存在"));
                continue;
            };
            if !fragment.is_empty()
                && target
                    .extension()
                    .is_some_and(|e| e == std::ffi::OsStr::new("html"))
            {
                if !id_cache.contains_key(&target) {
                    let text = fs::read_to_string(&target)
                        .map_err(|e| format!("读取失败 {}: {e}", target.display()))?;
                    let ids: HashSet<String> = attr_values(&text, &["id"]).into_iter().collect();
                    id_cache.insert(target.clone(), ids);
                }
                let ids = id_cache.get(&target).expect("刚插入");
                if !ids.contains(&fragment) {
                    broken.push((page_url.clone(), raw, "锚点不存在"));
                }
            }
        }
    }

    let before = broken.len();
    broken.retain(|(page, raw, _)| !ignored.contains(&(page.clone(), raw.clone())));
    let skipped = before - broken.len();

    println!(
        "pages={} links={} broken={} ignored={}",
        pages.len(),
        checked,
        broken.len(),
        skipped
    );
    if broken.is_empty() {
        return Ok(true);
    }
    let mut reasons: Vec<(&str, usize)> = Vec::new();
    for (_, _, reason) in &broken {
        match reasons.iter_mut().find(|(r, _)| r == reason) {
            Some((_, n)) => *n += 1,
            None => reasons.push((reason, 1)),
        }
    }
    println!(
        "按原因: {{{}}}",
        reasons
            .iter()
            .map(|(r, n)| format!("'{r}': {n}"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    for (page, raw, reason) in broken.iter().take(40) {
        println!("  [{reason}] {page} -> {raw}");
    }
    if broken.len() > 40 {
        println!("  … 其余 {} 条", broken.len() - 40);
    }
    Ok(false)
}

fn url_of(root: &Path, path: &Path) -> Result<String, String> {
    let rel = path
        .strip_prefix(root)
        .map_err(|e| format!("路径不在产物目录内 {}: {e}", path.display()))?
        .to_string_lossy()
        .replace('\\', "/");
    if rel == "index.html" {
        return Ok("/".to_string());
    }
    if let Some(dir) = rel.strip_suffix("index.html") {
        return Ok(format!("/{dir}"));
    }
    Ok(format!("/{rel}"))
}

fn starts_with_skip_scheme(raw: &str) -> bool {
    const SKIP: &[&str] = &[
        "http://",
        "https://",
        "mailto:",
        "tel:",
        "javascript:",
        "data:",
        "//",
    ];
    let lower = raw.to_ascii_lowercase();
    SKIP.iter().any(|s| lower.starts_with(s))
}

/// 提取属性值：模拟 `\b(?:name1|name2)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))`（大小写不敏感）。
fn attr_values(text: &str, names: &[&str]) -> Vec<String> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let mut matched: Option<(&str, usize)> = None;
        for name in names {
            let n = name.as_bytes();
            if i + n.len() <= b.len()
                && b[i..i + n.len()].eq_ignore_ascii_case(n)
                && (i == 0 || !is_word_byte(b[i - 1]))
            {
                matched = Some((name, i + n.len()));
                break;
            }
        }
        let Some((_, mut j)) = matched else {
            i += 1;
            continue;
        };
        while j < b.len() && b[j].is_ascii_whitespace() {
            j += 1;
        }
        if j >= b.len() || b[j] != b'=' {
            i += 1;
            continue;
        }
        j += 1;
        while j < b.len() && b[j].is_ascii_whitespace() {
            j += 1;
        }
        if j >= b.len() {
            break;
        }
        let (value, next) = match b[j] {
            q @ (b'"' | b'\'') => {
                let start = j + 1;
                let mut k = start;
                while k < b.len() && b[k] != q {
                    k += 1;
                }
                (&text[start..k.min(b.len())], (k + 1).min(b.len()))
            }
            _ => {
                let start = j;
                let mut k = j;
                while k < b.len() && !b[k].is_ascii_whitespace() && b[k] != b'>' {
                    k += 1;
                }
                (&text[start..k], k)
            }
        };
        out.push(html_unescape(value));
        i = next.max(i + 1);
    }
    out
}

/// `html.unescape` 的常用子集：数字实体与常见命名实体。
fn html_unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        let Some(semi) = tail.find(';') else {
            out.push_str(tail);
            rest = "";
            break;
        };
        let entity = &tail[1..semi];
        let decoded = decode_entity(entity);
        match decoded {
            Some(ch) => {
                out.push(ch);
                rest = &tail[semi + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn decode_entity(entity: &str) -> Option<char> {
    if let Some(num) = entity.strip_prefix('#') {
        let code = if let Some(hex) = num.strip_prefix(['x', 'X']) {
            u32::from_str_radix(hex, 16).ok()?
        } else {
            num.parse::<u32>().ok()?
        };
        return char::from_u32(code).or(Some('\u{FFFD}'));
    }
    let ch = match entity {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        _ => return None,
    };
    Some(ch)
}

/// 百分号解码（UTF-8，非法序列替换）。
fn percent_decode(s: &str) -> String {
    percent_encoding::percent_decode_str(s)
        .decode_utf8_lossy()
        .into_owned()
}

/// 返回（查找候选路径列表，片段）。
fn resolve(root: &Path, page_url: &str, target: &str) -> (Vec<PathBuf>, String) {
    let base = Url::parse(&format!("http://sep.invalid{page_url}"))
        .unwrap_or_else(|_| Url::parse("http://sep.invalid/").expect("合法基址"));
    let joined = base.join(target).unwrap_or(base);
    let fragment = percent_decode(joined.fragment().unwrap_or(""));
    let full = percent_decode(joined.path());
    let mut parts: Vec<&str> = Vec::new();
    for seg in full.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    let clean = format!("/{}", parts.join("/"));
    if clean.ends_with('/') {
        return (
            vec![root.join(clean.trim_start_matches('/')).join("index.html")],
            fragment,
        );
    }
    let base_path = root.join(clean.trim_start_matches('/'));
    if base_path.extension().is_some() {
        return (vec![base_path], fragment);
    }
    (
        vec![
            root.join(clean.trim_start_matches('/')).join("index.html"),
            base_path.with_extension("html"),
        ],
        fragment,
    )
}

// ---------------------------------------------------------------------------
// 单元测试（钉住与 Python 版一致的语义）
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eager_fixes_first_body_image_only() {
        let html = "<img loading=\"lazy\" src=\"top\"><div data-pagefind-body><img loading=\"lazy\" src=\"a\"><img loading=\"lazy\" src=\"b\"></div>";
        let fixed = fix_page(html);
        assert!(fixed.contains("<img loading=\"eager\" src=\"a\">"));
        assert!(fixed.contains("<img loading=\"lazy\" src=\"b\">"));
        // 正文之前的不动
        assert!(fixed.starts_with("<img loading=\"lazy\" src=\"top\">"));
        // 幂等
        assert_eq!(fix_page(&fixed), fixed);
    }

    #[test]
    fn eager_no_body_or_no_image_is_noop() {
        assert_eq!(fix_page("<img loading=lazy>"), "<img loading=lazy>");
        assert_eq!(
            fix_page("<div data-pagefind-body>无图</div>"),
            "<div data-pagefind-body>无图</div>"
        );
    }

    #[test]
    fn eager_handles_unquoted_and_uppercase() {
        let html = "<p data-pagefind-body><IMG SRC=x LOADING=LAZY>";
        // 属性名大写但值是 LAZY（大写）→ Python 只替换小写 `loading=lazy`，不命中
        assert_eq!(fix_page(html), html);
        let html2 = "<p data-pagefind-body><img loading=lazy src=x>";
        assert_eq!(
            fix_page(html2),
            "<p data-pagefind-body><img loading=eager src=x>"
        );
    }

    #[test]
    fn eager_img_boundary() {
        // <image 不算 <img
        let html = "<p data-pagefind-body><image loading=lazy><img loading=lazy>";
        let fixed = fix_page(html);
        assert!(fixed.contains("<image loading=lazy>"));
        assert!(fixed.contains("<img loading=eager>"));
    }

    #[test]
    fn percentile_matches_python() {
        assert_eq!(percentile(vec![], 0.95), 0);
        assert_eq!(percentile((1..=100).collect(), 0.95), 96);
        assert_eq!(percentile(vec![7], 0.95), 7);
        assert_eq!(percentile(vec![3, 1, 2], 0.5), 2);
    }

    #[test]
    fn attr_values_quotes_and_boundaries() {
        let text = r#"<a href="/a" HREF='/b' data-src=x src = "c d">"#;
        assert_eq!(
            attr_values(text, &["href", "src"]),
            vec!["/a", "/b", "x", "c d"]
        );
    }

    #[test]
    fn attr_values_unescapes_entities() {
        assert_eq!(
            attr_values(r#"<a href="/x?a=1&amp;b=2">"#, &["href"]),
            vec!["/x?a=1&b=2"]
        );
    }

    #[test]
    fn resolve_directory_and_file() {
        let root = Path::new("/pub");
        let (c, f) = resolve(root, "/a/b/", "../c.html#x");
        assert_eq!(f, "x");
        assert_eq!(c, vec![PathBuf::from("/pub/a/c.html")]);
        let (c, _) = resolve(root, "/a/b.html", "c");
        assert_eq!(
            c,
            vec![
                PathBuf::from("/pub/a/c/index.html"),
                PathBuf::from("/pub/a/c.html")
            ]
        );
        let (c, _) = resolve(root, "/a/b/", "/x/y/");
        // 与 Python 版一致：规范化后尾斜杠丢失，走“无后缀”双候选。
        assert_eq!(
            c,
            vec![
                PathBuf::from("/pub/x/y/index.html"),
                PathBuf::from("/pub/x/y.html")
            ]
        );
    }

    #[test]
    fn resolve_percent_encoded() {
        let root = Path::new("/pub");
        let (c, f) = resolve(root, "/a/", "b%20c.html#f%20g");
        assert_eq!(c, vec![PathBuf::from("/pub/a/b c.html")]);
        assert_eq!(f, "f g");
    }

    #[test]
    fn url_of_shapes() {
        let root = Path::new("/pub");
        assert_eq!(url_of(root, &root.join("index.html")).unwrap(), "/");
        assert_eq!(url_of(root, &root.join("a/index.html")).unwrap(), "/a/");
        assert_eq!(url_of(root, &root.join("a/b.html")).unwrap(), "/a/b.html");
    }

    #[test]
    fn html_unescape_subset() {
        assert_eq!(html_unescape("a&amp;b&#65;&#x42;"), "a&bAB");
        assert_eq!(html_unescape("&unknown;"), "&unknown;");
    }

    #[test]
    fn float_render_matches_python_repr() {
        assert_eq!(render_float(336.5), "336.5");
        assert_eq!(render_float(0.0), "0.0");
        assert_eq!(render_float(2468.2), "2468.2");
    }
}
