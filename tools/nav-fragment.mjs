// 从构建后的首页抽取完整侧栏树，写成 /nav/<lang>.html。
// 侧栏在首页由 Tera 以 expand_all 渲染；片段保留精确 DOM，nav.js 无需再用 JS 重建。
// 必须在 Pagefind 之后运行，避免搜索索引把片段当页面。

import { mkdir, readFile, writeFile } from "node:fs/promises";
import { resolve, relative } from "node:path";

const root = resolve(import.meta.dir, "..");
const publicDir = resolve(root, "public");
const outDir = resolve(publicDir, "nav");

function insidePublic(path) {
  const rel = relative(publicDir, path);
  return rel !== "" && !rel.startsWith("..") && !rel.includes(":");
}

const sources = [
  ["zh", resolve(publicDir, "index.html")],
  ["en", resolve(publicDir, "en", "index.html")],
];

await mkdir(outDir, { recursive: true });

for (const [lang, source] of sources) {
  if (!insidePublic(source)) throw new Error(`源文件不在 public 内: ${source}`);
  const html = await readFile(source, "utf8");
  const match = html.match(
    /<nav\b[^>]*class=(?:"sep-sidebar-nav"|'sep-sidebar-nav'|sep-sidebar-nav)[^>]*>[\s\S]*?<\/nav>/,
  );
  if (!match) throw new Error(`${source} 里找不到 sep-sidebar-nav`);
  if (!match[0].includes("sep-nav")) throw new Error(`${source} 的侧栏片段不完整`);
  const fragment = `<!doctype html>
<html lang="${lang}">
<head><meta charset="utf-8"><title>nav</title><meta name="robots" content="noindex"></head>
<body data-pagefind-ignore>${match[0]}</body>
</html>
`;
  const target = resolve(outDir, `${lang}.html`);
  if (!insidePublic(target)) throw new Error(`目标文件不在 public 内: ${target}`);
  await writeFile(target, fragment, "utf8");
  console.log(`nav/${lang}.html ${Buffer.byteLength(fragment)} bytes`);
}
