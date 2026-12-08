import { describe, expect, it } from 'bun:test';
import { parseHTML } from 'linkedom';
import { markdownToHtml } from './html';

describe('markdownToHtml', () => {
  it('exports block structure the way the composer does', () => {
    const { html } = markdownToHtml('# Title\n\nSome **bold** text.\n');

    expect(html).toContain('<h1>');
    expect(html).toContain('<strong');
    expect(html).toContain('Title');
  });

  it('keeps link hrefs', () => {
    const { html } = markdownToHtml('A [runbook](https://macro.com/runbook).');

    expect(html).toContain('href="https://macro.com/runbook"');
  });

  it('renders tables through the app transformers', () => {
    const { html } = markdownToHtml('| a | b |\n| - | - |\n| 1 | 2 |\n');

    expect(html).toContain('<table>');
    expect(html).not.toContain('| a | b |');
  });

  it('renders a numbered list with bold inside an item', () => {
    const { html, text } = markdownToHtml(
      '1. **First** step\n2. Second step\n'
    );

    expect(html).toContain('<ol>');
    expect(html).toContain('<li>');
    expect(html).toContain('<strong');
    expect(html).not.toContain('**');
    expect(text).toContain('Second step');
  });

  it('renders a bulleted list', () => {
    const { html } = markdownToHtml('- apples\n- pears\n');

    expect(html).toContain('<ul>');
    expect(html).toContain('pears');
    expect(html).not.toContain('- apples');
  });

  it("renders a check list without the editor's task-list bar", () => {
    const { html, text } = markdownToHtml(
      '- [ ] call back\n- [x] send notes\n'
    );

    expect(html).toContain('role="checkbox"');
    expect(html).toContain('aria-checked="true"');
    expect(html).not.toContain('[ ]');
    expect(html).not.toContain('mdtl-bar-mount');
    const { document } = parseHTML(`<html><body>${html}</body></html>`);
    expect(
      Array.from(document.querySelectorAll('li')).map(
        (item) => item.textContent
      )
    ).toEqual(['☐ call back', '☑ send notes']);
    expect(text).toContain('☐ call back');
    expect(text).toContain('☑ send notes');
  });

  it('marks nested checklist leaves in both email parts', () => {
    const { html, text } = markdownToHtml(
      '# Agenda\n\n- [x] Parent\n    - [ ] Child\n- [ ] Last\n\n- Plain bullet'
    );
    const { document } = parseHTML(`<html><body>${html}</body></html>`);
    expect(
      Array.from(document.querySelectorAll('[data-email-checkbox]')).map(
        (marker) => marker.parentElement?.textContent
      )
    ).toEqual(['☑ Parent☐ Child', '☐ Child', '☐ Last']);
    expect(text).toContain('☑ Parent');
    expect(text).toContain('☐ Child');
    expect(text).toContain('☐ Last');
    expect(text).not.toContain('☐ Plain bullet');
  });

  it('keeps bare URLs, emoji headings and literal text as written', () => {
    const { html } = markdownToHtml(
      '# 🎉 Launch\n\nSee https://example.com for $1.00 each.\n\n\\- name\n'
    );

    expect(html).toContain('<h1>');
    expect(html).toContain('🎉 Launch');
    expect(html).toContain('href="https://example.com"');
    expect(html).toContain('$1.00 each.');
    expect(html).toContain('- name');
    expect(html).not.toContain('<ul>');
    expect(html).not.toContain('data-lexical-equation');
  });

  it('returns a plain-text alternative alongside the html', () => {
    const { text } = markdownToHtml('# Title\n\nSome **bold** text.\n');

    expect(text).toContain('Title');
    expect(text).not.toContain('**');
  });

  it('restores the globals the DOM shim installs', () => {
    const before = globalThis.document;

    markdownToHtml('hello');

    expect(globalThis.document).toBe(before);
  });
});
