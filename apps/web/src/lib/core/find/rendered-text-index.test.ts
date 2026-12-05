import {
  findTextPattern,
  findTextRanges,
} from '@core/component/find-highlights';
import { createRoot } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createRenderedTextIndex, findRow } from './rendered-text-index';

const row = (key: string, revision: string | undefined, html: string) => {
  const element = document.createElement('div');
  for (const [name, value] of Object.entries(findRow(key, revision)))
    element.setAttribute(name, value);
  element.innerHTML = html;
  return element;
};

describe('createRenderedTextIndex', () => {
  let list: HTMLElement;
  beforeEach(() => {
    vi.useFakeTimers();
    list = document.createElement('div');
    document.body.append(list);
  });
  afterEach(() => {
    vi.useRealTimers();
    document.body.innerHTML = '';
  });

  const mount = (maxRows?: number) =>
    createRoot((dispose) => ({
      index: createRenderedTextIndex({
        root: () => list,
        enabled: () => true,
        maxRows,
      }),
      dispose,
    }));

  it('reads what each row renders as it mounts, and keeps it after it unmounts', async () => {
    list.append(
      row('m1', 'r1', '<p>Ada <time>6:42 AM</time></p><p>shipped</p>')
    );
    const { index, dispose } = mount();
    await vi.runAllTimersAsync();
    expect(index.textOf('m1', 'r1')).toBe(
      '\u0000Ada 6:42 AM\u0000\u0000shipped\u0000'
    );
    list.append(row('m2', 'r1', '<p>Oct 16</p>'));
    await vi.runAllTimersAsync();
    list.innerHTML = '';
    await vi.runAllTimersAsync();
    expect(index.textOf('m2', 'r1')).toContain('Oct 16');
    expect(index.stats().rows).toBe(2);
    dispose();
  });

  it('gives no text for a row changed since it was read, and reads it again as it changes', async () => {
    const element = row('m1', 'r1', '<p>first</p>');
    list.append(element);
    const { index, dispose } = mount();
    await vi.runAllTimersAsync();
    expect(index.textOf('m1', 'r2')).toBeUndefined();
    element.setAttribute('data-find-revision', 'r2');
    element.innerHTML = '<p>edited</p>';
    await vi.runAllTimersAsync();
    expect(index.textOf('m1', 'r2')).toContain('edited');
    dispose();
  });

  it('gives a row the text of its own elements, not of rows inside it', async () => {
    // A thread: its root's row holds a divider, the root, and a reply.
    const thread = row('root', undefined, '<p>Today</p>');
    thread.append(row('root', 'r1', '<p>root text</p>'));
    thread.append(row('reply', 'r1', '<p>reply text</p>'));
    list.append(thread);
    const { index, dispose } = mount();
    await vi.runAllTimersAsync();
    const rootText = index.textOf('root', 'r1') ?? '';
    expect(rootText).toContain('Today');
    expect(rootText.match(/root text/g)).toHaveLength(1);
    expect(rootText).not.toContain('reply text');
    expect(index.textOf('reply', 'r1')).toContain('reply text');
    // Highlights reach the same text: each match once, in its own row.
    const pattern = findTextPattern('text');
    if (!pattern) throw new Error('no pattern');
    const found = [...index.targets(list)].flatMap((target) =>
      findTextRanges(target.element, pattern, target.skip).map(
        (range) => `${target.key}:${range.startContainer.textContent}`
      )
    );
    expect(found.sort()).toEqual(['reply:reply text', 'root:root text']);
    dispose();
  });

  it('keeps at most its bound of rows, the least recently read leaving first', async () => {
    for (let i = 0; i < 5; i++)
      list.append(row(`m${i}`, 'r', `<p>row ${i}</p>`));
    const { index, dispose } = mount(3);
    await vi.runAllTimersAsync();
    expect(index.stats().rows).toBe(3);
    expect(index.textOf('m0', 'r')).toBeUndefined();
    expect(index.textOf('m4', 'r')).toContain('row 4');
    dispose();
  });
});
