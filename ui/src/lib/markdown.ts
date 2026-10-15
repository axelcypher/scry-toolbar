// Markdown for previews and AI answers, sanitised for the web view.

import DOMPurify from 'dompurify';
import { marked } from 'marked';

let hooked = false;

/** Links become plain text with the address as tooltip: nothing in a preview navigates the web
 *  view or opens a program; opening is the job of the result's actions. */
function installHook(): void {
  if (hooked) return;
  hooked = true;
  DOMPurify.addHook('afterSanitizeAttributes', (node) => {
    if (node.tagName === 'A') {
      const href = node.getAttribute('href');
      node.removeAttribute('href');
      node.removeAttribute('target');
      if (href) node.setAttribute('title', href);
      node.setAttribute('class', 'link');
    }
  });
}

export function renderMarkdown(md: string): string {
  installHook();
  const html = marked.parse(md, { async: false, gfm: true, breaks: false });
  return DOMPurify.sanitize(html, {
    FORBID_TAGS: ['style', 'script', 'iframe', 'form', 'input', 'img', 'video', 'audio', 'object', 'embed'],
    FORBID_ATTR: ['style'],
  });
}
