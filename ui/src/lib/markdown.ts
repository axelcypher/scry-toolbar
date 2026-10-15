// Markdown for previews and AI answers, sanitised for the web view.
//
// Both show text from outside: notes and files, and answers of programs that read web pages. The
// result is plain HTML that loads nothing and navigates nowhere:
// - only an allow list of text elements of the HTML namespace (no SVG, no MathML, no images,
//   media, frames, forms, styles or scripts);
// - only the attributes `title`, `align`, `colspan`, `rowspan`, `start`, `reversed` and `open`
//   (no `href`, `src`, `srcset`, `background`, `poster`, `ping`, `style`, `formaction`,
//   `xlink:href`, event handlers or anything else that loads or acts);
// - links become text, with their address as tooltip: opening something is the job of the
//   result's actions (in the default browser), never of the text;
// - Markdown images show their alt text; the image is not loaded.
// The CSP (`img-src` without the network) and the navigation guard of the app stand behind it.

import DOMPurify from 'dompurify';
import { Marked, type Tokens } from 'marked';

const ALLOWED_TAGS = [
  'a',
  'abbr',
  'b',
  'blockquote',
  'br',
  'caption',
  'cite',
  'code',
  'dd',
  'del',
  'details',
  'div',
  'dl',
  'dt',
  'em',
  'h1',
  'h2',
  'h3',
  'h4',
  'h5',
  'h6',
  'hr',
  'i',
  'ins',
  'kbd',
  'li',
  'mark',
  'ol',
  'p',
  'pre',
  'q',
  's',
  'samp',
  'small',
  'span',
  'strong',
  'sub',
  'summary',
  'sup',
  'table',
  'tbody',
  'td',
  'tfoot',
  'th',
  'thead',
  'tr',
  'u',
  'ul',
  'var',
  'wbr',
];

const ALLOWED_ATTR = ['title', 'align', 'colspan', 'rowspan', 'start', 'reversed', 'open'];

const HTML_NAMESPACE = 'http://www.w3.org/1999/xhtml';

function escapeHtml(text: string): string {
  return text.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
}

const markdown = new Marked({
  gfm: true,
  breaks: false,
  renderer: {
    // The alt text of an image stands in for it; nothing is loaded.
    image({ text }: Tokens.Image): string {
      return escapeHtml(text);
    },
  },
});

let hooked = false;

function installHooks(): void {
  if (hooked) return;
  hooked = true;
  // Before the attributes are filtered: a link keeps its address only as tooltip.
  DOMPurify.addHook('beforeSanitizeAttributes', (node) => {
    if (node.nodeName.toLowerCase() !== 'a' || !(node instanceof Element)) return;
    const href = node.getAttribute('href') ?? node.getAttribute('xlink:href');
    if (href) node.setAttribute('title', href);
  });
  DOMPurify.addHook('afterSanitizeAttributes', (node) => {
    if (node.nodeName.toLowerCase() === 'a' && node instanceof Element) node.setAttribute('class', 'link');
  });
}

export function renderMarkdown(md: string): string {
  installHooks();
  const html = markdown.parse(md, { async: false });
  return DOMPurify.sanitize(html, {
    ALLOWED_TAGS,
    ALLOWED_ATTR,
    ALLOWED_NAMESPACES: [HTML_NAMESPACE],
    ALLOW_DATA_ATTR: false,
    ALLOW_ARIA_ATTR: false,
  });
}
