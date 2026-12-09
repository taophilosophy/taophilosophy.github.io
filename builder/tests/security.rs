//! 构建器输入边界回归：输出路径、符号链接、docs/public 命名空间。
//! 用最小 docs fixture 验证拒绝路径在写源码/删目录之前生效。

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_site(name: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let root =
        std::env::temp_dir().join(format!("sep-builder-{name}-{}-{stamp}", std::process::id()));
    fs::create_dir_all(&root).expect("创建临时目录");
    root
}

fn write(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("创建父目录");
    }
    fs::write(path, text).expect("写 fixture");
}

fn fixture(root: &Path) {
    write(&root.join("docs/README.md"), "# Home\n");
    write(&root.join("docs/en/README.md"), "# Home\n");
    write(&root.join("docs/zh/SUMMARY.md"), "## A\n\n");
    write(&root.join("docs/baseline/entries.json"), "{\"entries\":[]}");
}

fn run(root: &Path, out: &str, static_dir: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sep-site-builder"))
        .current_dir(root)
        .args(["--docs", "docs", "--out", out, "--static", static_dir])
        .output()
        .expect("运行 builder")
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).to_string()
}

#[test]
fn minimal_build_succeeds() {
    let root = temp_site("ok");
    fixture(&root);
    let out = run(&root, "content", "static");
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(root.join("content/_index.md").is_file());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn rejects_output_dot() {
    let root = temp_site("dot");
    fixture(&root);
    let out = run(&root, ".", "static");
    assert!(!out.status.success());
    assert!(stderr(&out).contains("输出路径"), "{}", stderr(&out));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn rejects_output_parent() {
    let root = temp_site("parent");
    fixture(&root);
    let out = run(&root, "..", "static");
    assert!(!out.status.success());
    assert!(stderr(&out).contains(".."), "{}", stderr(&out));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn rejects_output_inside_docs() {
    let root = temp_site("inside");
    fixture(&root);
    let out = run(&root, "docs/content", "static");
    assert!(!out.status.success());
    assert!(stderr(&out).contains("重叠"), "{}", stderr(&out));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn rejects_unknown_public_asset() {
    let root = temp_site("public");
    fixture(&root);
    write(&root.join("docs/public/js/theme.js"), "alert(1)\n");
    let out = run(&root, "content", "static");
    assert!(!out.status.success());
    assert!(stderr(&out).contains("允许清单"), "{}", stderr(&out));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn copies_symbols_into_both_trees() {
    let root = temp_site("symbols");
    fixture(&root);
    write(&root.join("docs/public/symbols/inpho.png"), "png\n");
    let out = run(&root, "content", "static");
    assert!(out.status.success(), "{}", stderr(&out));
    // 中文页在根深度解析 `/symbols/`，英文页解析 `/en/symbols/`。
    assert!(root.join("static/symbols/inpho.png").is_file());
    assert!(root.join("static/en/symbols/inpho.png").is_file());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn math_contract_marks_real_math_and_skips_link_labels() {
    let root = temp_site("math");
    fixture(&root);
    write(
        &root.join("docs/en/a/math.md"),
        "# Math\n\n\\[x_1\\]\n\n[insolubles \\[= *insolubilia*\\]](insolubles.md)\n",
    );
    let out = run(&root, "content", "static");
    assert!(out.status.success(), "{}", stderr(&out));
    let body = fs::read_to_string(root.join("content/a/math.en.md")).expect("读暂存页");
    assert!(body.contains("sep-math sep-math-display"), "{body}");
    assert!(body.contains("&#92;&#91;x&#95;1&#92;&#93;"), "{body}");
    assert!(!body.contains("sep-math\">[= *insolubilia*]"), "{body}");
    let _ = fs::remove_dir_all(&root);
}

#[cfg(unix)]
#[test]
fn rejects_symlinked_markdown() {
    use std::os::unix::fs::symlink;

    let root = temp_site("symlink-md");
    fixture(&root);
    let target = root.join("docs/README.md");
    let link = root.join("docs/zh/a/link.md");
    fs::create_dir_all(link.parent().expect("父目录")).expect("创建目录");
    symlink(&target, &link).expect("创建符号链接");
    let out = run(&root, "content", "static");
    assert!(!out.status.success());
    assert!(stderr(&out).contains("符号链接"), "{}", stderr(&out));
    let _ = fs::remove_dir_all(&root);
}

#[cfg(unix)]
#[test]
fn rejects_symlinked_asset() {
    use std::os::unix::fs::symlink;

    let root = temp_site("symlink-asset");
    fixture(&root);
    let target = root.join("docs/README.md");
    let link = root.join("docs/zh/assets/leak.bin");
    fs::create_dir_all(link.parent().expect("父目录")).expect("创建目录");
    symlink(&target, &link).expect("创建符号链接");
    let out = run(&root, "content", "static");
    assert!(!out.status.success());
    assert!(stderr(&out).contains("符号链接"), "{}", stderr(&out));
    let _ = fs::remove_dir_all(&root);
}

#[cfg(unix)]
#[test]
fn rejects_backslash_directory_name() {
    let root = temp_site("backslash-dir");
    fixture(&root);
    // Linux 允许反斜杠出现在目录名中；`..\..\escaped` 会被构建器转成
    // `../../escaped`，若不做 containment 检查就会写出 content/ 之外。
    let dir = root.join("docs/zh/a\\..\\..\\escaped");
    fs::create_dir_all(&dir).expect("创建反斜杠目录");
    write(&dir.join("page.md"), "# Page\n");
    let out = run(&root, "content", "static");
    assert!(!out.status.success(), "反斜杠目录必须被拒绝");
    assert!(
        stderr(&out).contains("反斜杠") || stderr(&out).contains("控制字符"),
        "{}",
        stderr(&out)
    );
    assert!(!root.join("escaped").exists(), "不得写出 content 之外");
    let _ = fs::remove_dir_all(&root);
}
