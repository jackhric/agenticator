import { randomBytes } from 'node:crypto';
import { readFile } from 'node:fs/promises';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { net, protocol } from 'electron';
import { appScheme, rendererHost } from '../shared/ipc.ts';
import { resolveAppPath } from './app-path.ts';
import { contentSecurityPolicy, styleNoncePlaceholder } from './csp.ts';

export function registerAppScheme(): void {
  protocol.registerSchemesAsPrivileged([
    { scheme: appScheme, privileges: { standard: true, secure: true, supportFetchAPI: true } },
  ]);
}

export function serveRenderer(root: string): void {
  const policy = contentSecurityPolicy(undefined);
  const index = path.join(root, 'index.html');
  protocol.handle(appScheme, async (request) => {
    const url = new URL(request.url);
    const file = url.host === rendererHost ? resolveAppPath(root, url.pathname) : null;
    if (file === null) return new Response('Not found', { status: 404 });
    if (file === index) {
      const nonce = randomBytes(16).toString('base64');
      const html = await readFile(index, 'utf8');
      return new Response(html.replaceAll(styleNoncePlaceholder, nonce), {
        headers: {
          'Content-Type': 'text/html; charset=utf-8',
          'Content-Security-Policy': contentSecurityPolicy(undefined, nonce),
          'X-Content-Type-Options': 'nosniff',
        },
      });
    }
    const upstream = await net.fetch(pathToFileURL(file).toString());
    const headers = new Headers(upstream.headers);
    headers.set('Content-Security-Policy', policy);
    headers.set('X-Content-Type-Options', 'nosniff');
    return new Response(upstream.body, { status: upstream.status, headers });
  });
}
