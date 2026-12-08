// 质量测试用的静态服务器：只服务主题 demo 的 public/，缺少路径回 404.html。
import { resolve, relative } from "node:path";

const root = resolve(
  process.env.THEME_PUBLIC || resolve(import.meta.dir, "..", "..", "themes", "zola-sep", "public"),
);
const port = Number(process.env.PORT || 4173);

function inside(base, path) {
  const rel = relative(base, path);
  return rel !== "" && !rel.startsWith("..") && !rel.includes(":");
}

Bun.serve({
  port,
  async fetch(request) {
    const url = new URL(request.url);
    let pathname = decodeURIComponent(url.pathname);
    if (pathname.endsWith("/")) pathname += "index.html";
    const file = resolve(root, "." + pathname);
    if (!inside(root, file)) return new Response("forbidden", { status: 403 });
    const asset = Bun.file(file);
    if (await asset.exists()) {
      return new Response(asset, { headers: { "content-type": asset.type } });
    }
    const notFound = Bun.file(resolve(root, "404.html"));
    if (await notFound.exists()) {
      return new Response(notFound, { status: 404, headers: { "content-type": "text/html; charset=utf-8" } });
    }
    return new Response("not found", { status: 404 });
  },
});

console.log(`quality server: http://127.0.0.1:${port}/ -> ${root}`);
