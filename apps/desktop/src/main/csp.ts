export const styleNoncePlaceholder = '__CSP_NONCE__';

export function contentSecurityPolicy(devOrigin: string | undefined, styleNonce?: string): string {
  const directives: Record<string, string[]> = {
    'default-src': ["'none'"],
    'script-src': ["'self'"],
    'style-src': ["'self'"],
    'img-src': ["'self'", 'data:'],
    'font-src': ["'self'"],
    'connect-src': ["'self'"],
    'base-uri': ["'none'"],
    'form-action': ["'none'"],
    'frame-ancestors': ["'none'"],
    'object-src': ["'none'"],
  };
  if (styleNonce !== undefined) directives['style-src'] = ["'self'", `'nonce-${styleNonce}'`];
  if (devOrigin !== undefined) {
    const socket = devOrigin.replace(/^http/, 'ws');
    directives['script-src'] = ["'self'", "'unsafe-inline'", devOrigin];
    directives['style-src'] = ["'self'", "'unsafe-inline'", devOrigin];
    directives['connect-src'] = ["'self'", devOrigin, socket];
  }
  return Object.entries(directives)
    .map(([name, values]) => `${name} ${values.join(' ')}`)
    .join('; ');
}
