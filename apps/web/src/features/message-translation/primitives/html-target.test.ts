import { describe, expect, it } from 'vitest';
import { htmlTranslationTarget } from './html-target';

describe('email text targets', () => {
  it('translates text nodes without replacing markup, links, or image resources', () => {
    const host = document.createElement('div');
    const root = host.attachShadow({ mode: 'open' });
    root.innerHTML =
      '<style>p { color: red }</style><p>Bonjour <b>monde</b> 👋</p><a href="https://example.com">Lire</a><img src="cid:image"><blockquote>Merci</blockquote><code>const x = 1</code><span translate="no">Protected</span>';
    const image = root.querySelector('img');
    const link = root.querySelector('a');
    const quote = root.querySelector('blockquote');
    const target = htmlTranslationTarget(root);
    expect(target.segments).toEqual(['Bonjour', 'monde', 'Lire', 'Merci']);
    target.apply(['Hello', 'world']);
    expect(root.querySelector('p')?.textContent).toBe('Hello world 👋');
    expect(quote?.textContent).toBe('Merci');
    target.apply(['Hello', 'world', 'Read', 'Thanks']);
    expect(quote?.textContent).toBe('Thanks');
    expect(root.querySelector('img')).toBe(image);
    expect(root.querySelector('a')).toBe(link);
    expect(link?.getAttribute('href')).toBe('https://example.com');
    expect(root.querySelector('code')?.textContent).toBe('const x = 1');
    expect(root.querySelector('[translate=no]')?.textContent).toBe('Protected');
    target.restore();
    expect(root.querySelector('p')?.textContent).toBe('Bonjour monde 👋');
    expect(root.querySelector('blockquote')).toBe(quote);
    expect(quote?.textContent).toBe('Merci');
  });

  it('excludes hidden preheaders from detection and translation', () => {
    const root = document.createElement('div');
    root.innerHTML =
      '<div style="display: none"><span>Hidden preheader in another language</span></div><p>Bonjour le monde</p><div style="visibility: hidden">Invisible preview</div><div style="opacity: 0">Transparent preview</div><div style="font-size: 0">Zero-size preview</div><div style="max-height: 0; overflow: hidden">Clipped preview</div>';
    document.body.append(root);
    const target = htmlTranslationTarget(root);
    expect(target.segments).toEqual(['Bonjour le monde']);
    target.apply(['Hello world']);
    expect(root.querySelector('span')?.textContent).toBe(
      'Hidden preheader in another language'
    );
    expect(root.querySelector('p')?.textContent).toBe('Hello world');
    target.restore();
    expect(root.querySelector('p')?.textContent).toBe('Bonjour le monde');
    root.remove();
  });
  it('writes markup-shaped model output as literal text', () => {
    const root = document.createElement('div');
    root.innerHTML = '<p>Bonjour</p>';
    htmlTranslationTarget(root).apply(['<img src=x onerror=alert(1)>']);
    expect(root.querySelector('img')).toBeNull();
    expect(root.textContent).toBe('<img src=x onerror=alert(1)>');
  });
});
