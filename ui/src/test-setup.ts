import '@testing-library/jest-dom/vitest';
import { afterEach } from 'vitest';
import { clearMocks } from '@tauri-apps/api/mocks';
import { cleanup } from '@testing-library/svelte';

// jsdom lacks these; components use them.
class ResizeObserverStub {
  observe(): void {}
  unobserve(): void {}
  disconnect(): void {}
}
globalThis.ResizeObserver ??= ResizeObserverStub as unknown as typeof ResizeObserver;
Element.prototype.scrollIntoView ??= function scrollIntoView(): void {};

afterEach(async () => {
  cleanup();
  // Components unsubscribe from events asynchronously; let that finish before the mocks go.
  await new Promise((r) => setTimeout(r, 0));
  clearMocks();
});
