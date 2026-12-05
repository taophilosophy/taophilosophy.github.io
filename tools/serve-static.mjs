// 只读静态服务器，供 CDP 验收使用（只绑环回地址）。
// 用法：bun serve-static.mjs <目录> <端口>

import { stat } from 'node:fs/promises';
import { extname, join, normalize, resolve } from 'node:path';

const root = resolve(process.argv[2] || 'public');
const port = Number(process.argv[3] || 8092);
const HOST = '127.0.0.1';

const types = {
  '.html': 'text/html; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.jpeg': 'image/jpeg',
  '.webp': 'image/webp',
  '.avif': 'image/avif',
  '.woff2': 'font/woff2',
  '.ico': 'image/x-icon',
  '.wasm': 'application/wasm',
  '.xml': 'application/xml; charset=utf-8',
  '.txt': 'text/plain; charset=utf-8',
  '.pf_fragment': 'application/octet-stream',
  '.pf_index': 'application/octet-stream',
  '.pf_meta': 'application/octet-stream'
};

const server = Bun.serve({
  hostname: HOST,
  port,
  async fetch(request) {
    const url = new URL(request.url);
    if (url.hostname !== HOST) return new Response('forbidden', { status: 403 });
    let path = normalize(decodeURIComponent(url.pathname));
    if (path.includes('..')) return new Response('forbidden', { status: 403 });
    let file = join(root, path);
    try {
      let info = await stat(file);
      if (info.isDirectory()) {
        file = join(file, 'index.html');
        info = await stat(file);
      }
      const body = await Bun.file(file).arrayBuffer();
      return new Response(body, {
        headers: { 'content-type': types[extname(file).toLowerCase()] || 'application/octet-stream' }
      });
    } catch (e) {
      return new Response('not found: ' + path, { status: 404 });
    }
  }
});

console.log(`serving ${root} at http://${HOST}:${server.port}/`);
