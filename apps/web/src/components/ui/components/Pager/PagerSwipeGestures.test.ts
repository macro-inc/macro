import { describe, expect, it } from 'vitest';
import { canStartPagerSwipe } from './PagerSwipeGestures';

describe('Pager swipe admission', () => {
  it.each(['pre', 'code', 'table', 'div'])(
    'refuses horizontal scrolling inside a %s, including at its scroll edge',
    (tag) => {
      const scroller = document.createElement(tag);
      scroller.style.overflowX = 'auto';
      Object.defineProperties(scroller, {
        scrollWidth: { value: 800 },
        clientWidth: { value: 300 },
      });
      const child = document.createElement('span');
      scroller.append(child);
      let allowed: boolean | undefined;
      scroller.addEventListener('touchstart', (event) => {
        allowed = canStartPagerSwipe(event);
      });
      child.dispatchEvent(new Event('touchstart', { bubbles: true }));
      expect(allowed).toBe(false);
    }
  );
  it('refuses a horizontal code scroller inside a shadow-root event path', () => {
    const host = document.createElement('div');
    const root = host.attachShadow({ mode: 'open' });
    const code = document.createElement('pre');
    code.style.overflowX = 'auto';
    Object.defineProperties(code, {
      scrollWidth: { value: 800 },
      clientWidth: { value: 300 },
    });
    root.append(code);
    let allowed: boolean | undefined;
    host.addEventListener('touchstart', (event) => {
      allowed = canStartPagerSwipe(event);
    });
    code.dispatchEvent(
      new Event('touchstart', { bubbles: true, composed: true })
    );
    expect(allowed).toBe(false);
  });

  it('rejects Pager swipes from the entire inline diff preview', () => {
    const preview = document.createElement('div');
    preview.setAttribute('data-pager-swipe-ignore', '');
    const header = document.createElement('button');
    const expand = document.createElement('button');
    const code = document.createElement('span');
    preview.append(header, expand, code);
    for (const target of [preview, header, expand, code]) {
      let allowed: boolean | undefined;
      preview.addEventListener(
        'touchstart',
        (event) => {
          allowed = canStartPagerSwipe(event);
        },
        { once: true }
      );
      target.dispatchEvent(new Event('touchstart', { bubbles: true }));
      expect(allowed).toBe(false);
    }
  });

  it('allows a pager inside a dialog but rejects a dialog inside the pager', () => {
    const dialog = document.createElement('div');
    dialog.setAttribute('role', 'dialog');
    const viewport = document.createElement('div');
    const content = document.createElement('span');
    dialog.append(viewport);
    viewport.append(content);
    let allowed: boolean | undefined;
    viewport.addEventListener('touchstart', (event) => {
      allowed = canStartPagerSwipe(event, viewport);
    });
    content.dispatchEvent(new Event('touchstart', { bubbles: true }));
    expect(allowed).toBe(true);
    const nestedDialog = document.createElement('div');
    nestedDialog.setAttribute('role', 'dialog');
    viewport.append(nestedDialog);
    nestedDialog.dispatchEvent(new Event('touchstart', { bubbles: true }));
    expect(allowed).toBe(false);
  });

  it.each(['checkbox', 'radio', 'range', 'button'])(
    'leaves a %s input gesture with its control',
    (type) => {
      const input = document.createElement('input');
      input.type = type;
      let allowed: boolean | undefined;
      input.addEventListener('touchstart', (event) => {
        allowed = canStartPagerSwipe(event);
      });
      input.dispatchEvent(new Event('touchstart', { bubbles: true }));
      expect(allowed).toBe(false);
    }
  );
  it.each([
    'dialog',
    'editing',
    'input',
    'select',
    'contenteditable',
    'aria-modal',
    'data-corvu-drawer-content',
    'data-corvu-drawer-overlay',
    'data-drawer-scroll-body',
    'vertical',
  ])('handles %s admission without a second gesture tracker', (kind) => {
    const parent = document.createElement('div');
    const tag =
      kind === 'editing'
        ? 'textarea'
        : kind === 'input' || kind === 'select'
          ? kind
          : 'span';
    const child = document.createElement(tag);
    parent.append(child);
    if (kind === 'dialog') parent.setAttribute('role', 'dialog');
    if (kind === 'contenteditable')
      parent.setAttribute('contenteditable', 'true');
    if (kind === 'aria-modal') parent.setAttribute('aria-modal', 'true');
    if (kind.startsWith('data-')) parent.setAttribute(kind, '');
    if (kind === 'vertical') {
      parent.style.overflowY = 'auto';
      Object.defineProperties(parent, {
        scrollHeight: { value: 1200 },
        clientHeight: { value: 300 },
      });
    }
    let allowed: boolean | undefined;
    parent.addEventListener('touchstart', (event) => {
      allowed = canStartPagerSwipe(event);
    });
    child.dispatchEvent(new Event('touchstart', { bubbles: true }));
    expect(allowed).toBe(kind === 'vertical');
  });
});
