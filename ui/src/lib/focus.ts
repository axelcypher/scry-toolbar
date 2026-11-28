// Keeps the keyboard focus inside a modal dialog (an attachment: `{@attach trapFocus}`).

const FOCUSABLE = 'button:not(:disabled), [href], input:not(:disabled), select:not(:disabled), textarea:not(:disabled), [tabindex]:not([tabindex="-1"])';

/** The elements of `node` that Tab reaches, in order. */
function focusables(node: HTMLElement): HTMLElement[] {
  return [...node.querySelectorAll<HTMLElement>(FOCUSABLE)];
}

/**
 * Moves the focus into `node` (to the element marked `data-autofocus`, else the first one Tab
 * reaches, else `node` itself), keeps Tab and Shift+Tab inside it and gives the focus back to
 * the element that had it once `node` is removed.
 */
export function trapFocus(node: HTMLElement): () => void {
  const before = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  (node.querySelector<HTMLElement>('[data-autofocus]') ?? focusables(node)[0] ?? node).focus();

  const onkeydown = (e: KeyboardEvent): void => {
    if (e.key !== 'Tab') return;
    const items = focusables(node);
    const first = items[0];
    const last = items[items.length - 1];
    const active = document.activeElement;
    if (!first || !last) {
      e.preventDefault();
      node.focus();
    } else if (!(active instanceof Node) || !node.contains(active)) {
      e.preventDefault();
      first.focus();
    } else if (e.shiftKey && (active === first || active === node)) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && active === last) {
      e.preventDefault();
      first.focus();
    }
  };
  document.addEventListener('keydown', onkeydown, true);
  return () => {
    document.removeEventListener('keydown', onkeydown, true);
    if (before?.isConnected) before.focus();
  };
}
