import { describe, expect, it } from 'vitest';
import { type ClosedTab, createClosedTabHistory } from '../closed-tab-history';

const closed = (url: string, index = 0): ClosedTab => ({
  url,
  title: undefined,
  name: undefined,
  paneCount: 1,
  index,
});
const any = () => true;

describe('closed tab history', () => {
  it('reopens the most recently closed tab first, walking back on repeat', () => {
    const history = createClosedTabHistory();
    history.push(closed('/mail'));
    history.push(closed('/drive'));

    expect(history.pop(any)?.url).toBe('/drive');
    expect(history.pop(any)?.url).toBe('/mail');
    expect(history.pop(any)).toBeUndefined();
  });

  it('keeps only the newest closes past its bound', () => {
    const history = createClosedTabHistory(2);
    history.push(closed('/a'));
    history.push(closed('/b'));
    history.push(closed('/c'));

    expect(history.size()).toBe(2);
    expect(history.pop(any)?.url).toBe('/c');
    expect(history.pop(any)?.url).toBe('/b');
    expect(history.pop(any)).toBeUndefined();
  });

  it('skips and drops tabs that can no longer be restored', () => {
    const history = createClosedTabHistory();
    history.push(closed('/mail'));
    history.push(closed('/gone'));

    expect(history.pop((tab) => tab.url !== '/gone')?.url).toBe('/mail');
    expect(history.size()).toBe(0);
  });
});
