let current: string | undefined;

/**
 * Call once before rendering, with the nonce the page's `style-src` allows.
 * Radix dialogs lock scrolling through react-remove-scroll, whose only nonce
 * input besides its own `get-nonce` package is the `__webpack_nonce__` global.
 * Without it a strict policy blocks its `<style>` tag.
 */
export function setStyleNonce(nonce: string): void {
  current = nonce;
  Reflect.set(globalThis, '__webpack_nonce__', nonce);
}

export function styleNonce(): string | undefined {
  return current;
}
