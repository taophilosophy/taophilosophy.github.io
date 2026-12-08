// 产物预算与构建来源记录：HTML 总量、en/其它页 p95、CSS/JS/MathJax gzip、public 总量。
// 超限即失败；metrics.json 写入 public，供部署后审计。

import { readdir, readFile, writeFile } from "node:fs/promises";
import { resolve, relative, sep } from "node:path";

const root = resolve(import.meta.dir, "..");
const publicDir = resolve(root, "public");
const themeDir = resolve(root, "themes", "zola-sep");

const LIMITS = {
  public_mb: 900,
  html_mb: 520,
  en_p95_kb: 420,
  other_p95_kb: 60,
  max_html_kb: 1000,
  fonts_css_gzip_kb: 60,
  css_gzip_kb: 90,
  js_gzip_kb: 30,
  mathjax_gzip_kb: 700,
  sre_worker_gzip_kb: 220,
};

function inside(base, path) {
  const rel = relative(base, path);
  return rel !== "" && !rel.startsWith("..") && !rel.includes(":");
}

async function walk(dir, out = []) {
  for (const entry of await readdir(dir, { withFileTypes: true })) {
    const path = resolve(dir, entry.name);
    if (!inside(publicDir, path)) throw new Error(`路径越界: ${path}`);
    if (entry.isSymbolicLink()) throw new Error(`产物含符号链接: ${path}`);
    if (entry.isDirectory()) await walk(path, out);
    else out.push(path);
  }
  return out;
}

function percentile(sorted, p) {
  if (!sorted.length) return 0;
  const index = Math.min(sorted.length - 1, Math.floor(sorted.length * p));
  return sorted[index];
}

function kb(bytes) {
  return Math.round((bytes / 1024) * 10) / 10;
}

function mb(bytes) {
  return Math.round((bytes / 1048576) * 10) / 10;
}

function gzipSize(buffer) {
  return Bun.gzipSync(buffer).byteLength;
}

async function gzipFiles(files) {
  let total = 0;
  for (const file of files) total += gzipSize(await readFile(file));
  return total;
}

async function filesWithExt(dir, ext) {
  const files = [];
  for (const entry of await readdir(dir, { withFileTypes: true })) {
    if (entry.isFile() && entry.name.endsWith(ext)) files.push(resolve(dir, entry.name));
  }
  return files;
}

function run(cmd) {
  const proc = Bun.spawnSync({ cmd, stdout: "pipe", stderr: "pipe" });
  return proc.exitCode === 0 ? proc.stdout.toString().trim() : "unknown";
}

const files = await walk(publicDir);
const html = files.filter((f) => f.endsWith(".html"));
const enHtml = html.filter((f) => f.startsWith(resolve(publicDir, "en") + sep));
const otherHtml = html.filter((f) => !enHtml.includes(f) && !f.startsWith(resolve(publicDir, "nav") + sep));
const sizes = html.map((f) => Bun.file(f).size).sort((a, b) => a - b);
const enSizes = enHtml.map((f) => Bun.file(f).size).sort((a, b) => a - b);
const otherSizes = otherHtml.map((f) => Bun.file(f).size).sort((a, b) => a - b);

const cssFiles = await filesWithExt(resolve(themeDir, "static", "css"), ".css");
const jsFiles = await filesWithExt(resolve(themeDir, "static", "js"), ".js");
const fontsCss = resolve(themeDir, "static", "css", "fonts.css");
const mathjax = resolve(themeDir, "static", "mathjax", "tex-svg.js");
const sreWorker = resolve(themeDir, "static", "mathjax", "sre", "speech-worker.js");

const metrics = {
  public_mb: mb(files.reduce((sum, f) => sum + Bun.file(f).size, 0)),
  html_mb: mb(sizes.reduce((sum, n) => sum + n, 0)),
  html_count: html.length,
  html_p95_kb: kb(percentile(sizes, 0.95)),
  max_html_kb: kb(sizes.at(-1) ?? 0),
  en_p95_kb: kb(percentile(enSizes, 0.95)),
  other_p95_kb: kb(percentile(otherSizes, 0.95)),
  fonts_css_gzip_kb: kb(gzipSize(await readFile(fontsCss))),
  css_gzip_kb: kb(await gzipFiles(cssFiles)),
  js_gzip_kb: kb(await gzipFiles(jsFiles)),
  mathjax_gzip_kb: kb(gzipSize(await readFile(mathjax))),
  sre_worker_gzip_kb: kb(gzipSize(await readFile(sreWorker))),
};

const failures = Object.entries(LIMITS)
  .filter(([key, limit]) => metrics[key] > limit)
  .map(([key, limit]) => `${key}=${metrics[key]} 超过 ${limit}`);

const buildInfo = {
  generated_at: new Date().toISOString(),
  docs: run(["git", "-C", resolve(root, "docs"), "rev-parse", "HEAD"]),
  theme: run(["git", "-C", themeDir, "rev-parse", "HEAD"]),
  zola: run(["zola", "--version"]),
  bun: Bun.version,
  metrics,
  limits: LIMITS,
};

await writeFile(resolve(publicDir, "metrics.json"), JSON.stringify(buildInfo, null, 2) + "\n", "utf8");
console.log(JSON.stringify(metrics, null, 2));

if (failures.length) {
  for (const failure of failures) console.error(`budget: ${failure}`);
  process.exit(1);
}
