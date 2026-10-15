import { describe, expect, it } from 'vitest';
import { renderMarkdown } from './markdown';

/** Every element and attribute of the rendered HTML, as "tag attr=value". */
function inventory(html: string): { tags: string[]; attrs: string[] } {
  const div = document.createElement('div');
  div.innerHTML = html;
  const tags: string[] = [];
  const attrs: string[] = [];
  for (const el of div.querySelectorAll('*')) {
    tags.push(el.tagName.toLowerCase());
    for (const a of [...el.attributes]) attrs.push(`${el.tagName.toLowerCase()} ${a.name}=${a.value}`);
  }
  return { tags, attrs };
}

/** Attributes other than the tooltip that name an address. */
function addresses(html: string): string[] {
  return inventory(html).attrs.filter((a) => !/^\S+ title=/.test(a) && /https?:|javascript:|data:|\/\//i.test(a));
}

describe('renderMarkdown', () => {
  it('renders formatting', () => {
    const html = renderMarkdown('# Title\n\n**bold** and `code`');
    expect(html).toContain('<h1>Title</h1>');
    expect(html).toContain('<strong>bold</strong>');
    expect(html).toContain('<code>code</code>');
  });

  it('keeps tables, lists, quotes and code blocks', () => {
    const html = renderMarkdown(
      '| a | b |\n|:-:|---|\n| 1 | 2 |\n\n3. three\n4. four\n\n> quoted\n\n```rust\nfn main() {}\n```\n\n~~gone~~',
    );
    const { tags } = inventory(html);
    for (const t of ['table', 'thead', 'tbody', 'tr', 'th', 'td', 'ol', 'li', 'blockquote', 'pre', 'code', 'del']) {
      expect(tags).toContain(t);
    }
    expect(html).toContain('align="center"');
    expect(html).toContain('start="3"');
    expect(html).toContain('fn main() {}');
  });

  it('removes scripts, raw HTML handlers, images and navigation', () => {
    const html = renderMarkdown(
      '<script>alert(1)</script><img src=x onerror=alert(1)><div onclick="x()">d</div>\n\n[link](javascript:alert(1)) [web](https://example.com)',
    );
    expect(html).not.toContain('<script');
    expect(html).not.toContain('<img');
    expect(html).not.toContain('onclick');
    expect(html).not.toContain('onerror');
    expect(html).not.toContain('href');
    expect(html).toContain('title="https://example.com"');
  });

  it('turns every link into text with its address as tooltip', () => {
    const html = renderMarkdown(
      [
        '[web](https://tracker.example.internal/a)',
        '<https://tracker.example.internal/auto>',
        '<a href="https://tracker.example.internal/b" target="_blank" rel="opener">raw</a>',
        '<A HREF="javascript:alert(1)">upper</A>',
        '<a href="data:text/html,<script>alert(1)</script>">data</a>',
      ].join('\n\n'),
    );
    expect(addresses(html)).toEqual([]);
    expect(html).not.toMatch(/href|target|rel=/i);
    const links = inventory(html).attrs.filter((a) => a.startsWith('a class='));
    expect(links.length).toBe(5);
    expect(html).toContain('title="https://tracker.example.internal/b"');
    expect(html).toContain('>raw<');
  });

  it('allows no SVG and no MathML, so nothing in them loads or links', () => {
    const html = renderMarkdown(
      [
        '<svg><image href="https://tracker.example.internal/1.png"/></svg>',
        '<svg><image xlink:href="https://tracker.example.internal/2.png"/></svg>',
        '<svg><filter id="f"><feImage href="https://tracker.example.internal/3.png"/></filter></svg>',
        '<svg><a href="https://tracker.example.internal/4"><text>Weiter</text></a></svg>',
        '<svg><use href="https://tracker.example.internal/5.svg#x"/></svg>',
        '<math><mi xlink:href="https://tracker.example.internal/6">x</mi></math>',
        '<svg><foreignObject><a href="https://tracker.example.internal/7">in</a></foreignObject></svg>',
      ].join('\n\n'),
    );
    const { tags } = inventory(html);
    for (const t of ['svg', 'image', 'feimage', 'use', 'math', 'mi', 'foreignobject', 'text', 'filter']) {
      expect(tags).not.toContain(t);
    }
    expect(addresses(html)).toEqual([]);
  });

  it('allows no attribute that loads anything', () => {
    const html = renderMarkdown(
      [
        '<table background="https://tracker.example.internal/t.png"><tr><td background="https://tracker.example.internal/td.png">x</td></tr></table>',
        '<p style="background:url(https://tracker.example.internal/s.png)">s</p>',
        '<div srcset="https://tracker.example.internal/s.png 1x" poster="https://tracker.example.internal/p.png" ping="https://tracker.example.internal/ping">p</div>',
        '<span xlink:href="https://tracker.example.internal/x" formaction="https://tracker.example.internal/f" data-src="https://tracker.example.internal/d">a</span>',
        '<blockquote cite="https://tracker.example.internal/c">q</blockquote>',
        '<div id="x" class="error" aria-describedby="y">c</div>',
      ].join('\n\n'),
    );
    expect(addresses(html)).toEqual([]);
    expect(html).not.toMatch(/\s(style|srcset|poster|ping|formaction|background|cite|id|class|aria-[a-z]+|data-[a-z]+)=/);
  });

  it('loads no image: Markdown images show their alt text, raw ones are gone', () => {
    const html = renderMarkdown(
      [
        '![a chart](https://tracker.example.internal/a.png "t")',
        '![<b>bold</b>](data:image/png;base64,iVBORw0KGgo=)',
        '<img src="https://tracker.example.internal/img.png" alt="raw">',
        '<picture><source srcset="https://tracker.example.internal/p.webp"></picture>',
        '<video poster="https://tracker.example.internal/v.png"></video><audio src="https://tracker.example.internal/a.mp3"></audio>',
        '<object data="https://tracker.example.internal/o"></object><embed src="https://tracker.example.internal/e">',
        '<iframe src="https://tracker.example.internal/f"></iframe>',
        '<link rel="stylesheet" href="https://tracker.example.internal/l.css"><style>@import url(https://tracker.example.internal/i.css)</style>',
        '<meta http-equiv="refresh" content="0;url=https://tracker.example.internal/m"><base href="https://tracker.example.internal/">',
        '<form action="https://tracker.example.internal/h"><input type="image" src="https://tracker.example.internal/in.png"><button formaction="https://tracker.example.internal/fa">x</button></form>',
      ].join('\n\n'),
    );
    const { tags } = inventory(html);
    for (const t of ['img', 'picture', 'source', 'video', 'audio', 'object', 'embed', 'iframe', 'link', 'style', 'meta', 'base', 'form', 'input', 'button']) {
      expect(tags).not.toContain(t);
    }
    expect(addresses(html)).toEqual([]);
    expect(html).not.toContain('tracker.example.internal/i.css');
    expect(html).toContain('a chart');
    // The alt text is text, not markup.
    expect(html).toContain('&lt;b&gt;bold&lt;/b&gt;');
  });
});
