import { describe, expect, it } from 'vitest';
import { ownedCondition, scopeStylesheet } from './scope-css';

const TARGETS = {
  chrome: 111 << 16,
  firefox: 128 << 16,
  safari: (16 << 16) | (4 << 8),
};

/** The condition as the minified output writes it. */
const OWNED = ownedCondition().replaceAll(', ', ',');

function scope(css: string) {
  return scopeStylesheet(css, TARGETS);
}

describe('scopeStylesheet', () => {
  it('keeps every rule inside the components layer, under a reset sublayer', () => {
    const out = scope('.p-2{padding:.5rem}');
    expect(out.startsWith('@layer macro-components{@layer reset{')).toBe(true);
    expect(out).toContain('all:revert');
  });

  it('limits an ordinary rule to what the elements render, outside slots', () => {
    const out = scope('.p-2{padding:.5rem}');
    expect(out).toContain(`.p-2${OWNED}`);
    expect(out).not.toContain('@scope');
  });

  it('puts the condition on the subject, before a pseudo-element', () => {
    const out = scope('.a .b::before{content:""}');
    expect(out).toContain(`.a .b${OWNED}:before`);
  });

  it('moves document tokens onto the elements and drops body rules', () => {
    const out = scope(
      ':root{--color-ink:#000;margin:0}body{margin:0}html{font-family:Inter}'
    );
    expect(out).toContain('[data-macro-ui]{--color-ink:#000}');
    expect(out).toContain('[data-macro-ui]{font-family:Inter}');
    expect(out).not.toContain('body');
    expect(out).not.toMatch(/:root|html/);
  });

  it('applies a theme block on the elements', () => {
    const out = scope(
      '[data-theme-light=false]{--color-ink:#fff}:root[data-theme-light=true]{--color-ink:#000}'
    );
    expect(out).toContain('[data-theme-light=false][data-macro-ui]');
    expect(out).toContain('[data-macro-ui][data-theme-light=true]');
  });
});
