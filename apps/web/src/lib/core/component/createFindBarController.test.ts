import { createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it } from 'vitest';
import { createFindBarController } from './createFindBarController';

const MATCHES: Record<string, string[]> = {
  fix: ['fix-1', 'fix-2', 'fix-3', 'fix-4'],
  fox: ['fox-1', 'fox-2', 'fox-3'],
};

let dispose = () => {};
afterEach(() => dispose());

/**
 * A find bar whose results for the submitted words are derived again, as a
 * new list of the same matches, each time `derive` is called.
 */
function findBar() {
  const [derivation, setDerivation] = createSignal(0);
  const [matches, setMatches] = createSignal(MATCHES);
  const navigated: string[] = [];
  const controller = createRoot((disposeRoot) => {
    dispose = disposeRoot;
    return createFindBarController<string>(({ submittedQuery }) => ({
      results: () => {
        derivation();
        return [...(matches()[submittedQuery()] ?? [])];
      },
      isFetching: () => false,
      navigate: (match) => navigated.push(match),
    }));
  });
  const search = (words: string) => {
    controller.setQuery(words);
    controller.submit();
  };
  return {
    controller,
    navigated,
    search,
    derive: () => setDerivation((count) => count + 1),
    setMatches,
  };
}

describe('createFindBarController', () => {
  it('moves to a match only for a new search and for next or previous, however often the results are derived again', () => {
    const { controller, navigated, search, derive, setMatches } = findBar();
    controller.open();
    search('fix');
    controller.next();
    expect(navigated).toEqual(['fix-1', 'fix-2']);

    derive();
    derive();
    expect(navigated).toEqual(['fix-1', 'fix-2']);
    expect(controller.activeIndex()).toBe(2);

    setMatches({ ...MATCHES, fix: ['fix-1'] });
    expect(navigated).toEqual(['fix-1', 'fix-2']);
    expect(controller.activeIndex()).toBe(1);

    setMatches(MATCHES);
    controller.next();
    controller.previous();
    expect(navigated).toEqual(['fix-1', 'fix-2', 'fix-2', 'fix-1']);
  });

  it('starts a new search at its first match', () => {
    const { controller, navigated, search } = findBar();
    controller.open();
    search('fix');
    controller.next();

    search('fox');

    expect(navigated.at(-1)).toBe('fox-1');
    expect(controller.activeIndex()).toBe(1);
  });

  it('moves to the first match again when the same words are searched after a search that found nothing, or after closing', () => {
    const { controller, navigated, search } = findBar();
    controller.open();
    search('fix');
    controller.next();

    search('fixx');
    search('fix');
    expect(navigated).toEqual(['fix-1', 'fix-2', 'fix-1']);

    controller.next();
    controller.close();
    controller.open();
    search('fix');
    expect(navigated).toEqual(['fix-1', 'fix-2', 'fix-1', 'fix-2', 'fix-1']);
  });
});
