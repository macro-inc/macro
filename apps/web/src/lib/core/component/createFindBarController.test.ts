import { loadNextChannelFindPage } from '@app/features/channel/Channel/channel-find-query';
import { type Accessor, createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it } from 'vitest';
import { createFindBarController } from './createFindBarController';
import {
  type FindReplaceKeyEvent,
  resolveOfficeFindReplaceKey,
} from './officeFindReplace';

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
function findBar(pagination?: {
  hasNextPage: Accessor<boolean>;
  loadNextPage: () => Promise<unknown>;
}) {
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
      key: (match) => match,
      wrapNext: () => !pagination?.hasNextPage(),
      loadNextPage: pagination?.loadNextPage,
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
  it('advances after channel pagination first joins a refresh without adding a page', async () => {
    let refreshing = true;
    let pageCount = 1;
    let load = Promise.resolve();
    const { controller, navigated, search, setMatches } = findBar({
      hasNextPage: () => pageCount === 1,
      loadNextPage: () => {
        load = loadNextChannelFindPage({
          get data() {
            return { pageCount };
          },
          get hasNextPage() {
            return pageCount === 1;
          },
          fetchNextPage: async () => {
            if (refreshing) {
              refreshing = false;
              return;
            }
            pageCount++;
            setMatches({ ...MATCHES, fix: [...MATCHES.fix, 'fix-5'] });
          },
        });
        return load;
      },
    });
    controller.open();
    search('fix');
    controller.next();
    controller.next();
    controller.next();
    controller.next();
    await load;

    expect(controller.activeIndex()).toBe(5);
    expect(navigated).toEqual(['fix-1', 'fix-2', 'fix-3', 'fix-4', 'fix-5']);
  });

  it('waits at the loaded boundary and advances once when the requested page arrives', async () => {
    const [hasNextPage, setHasNextPage] = createSignal(true);
    let finishPage = () => {};
    const page = new Promise<void>((resolve) => {
      finishPage = resolve;
    });
    const { controller, navigated, search, setMatches } = findBar({
      hasNextPage,
      loadNextPage: () => page,
    });
    controller.open();
    search('fix');
    controller.next();
    controller.next();
    controller.next();

    controller.next();
    controller.next();
    expect(controller.activeIndex()).toBe(4);
    expect(navigated).toEqual(['fix-1', 'fix-2', 'fix-3', 'fix-4']);

    setMatches({ ...MATCHES, fix: [...MATCHES.fix, 'fix-5', 'fix-6'] });
    setHasNextPage(false);
    finishPage();
    await page;

    expect(controller.activeIndex()).toBe(5);
    expect(controller.canNext()).toBe(true);
    expect(navigated).toEqual(['fix-1', 'fix-2', 'fix-3', 'fix-4', 'fix-5']);
    controller.next();
    controller.next();
    expect(controller.activeIndex()).toBe(1);
    expect(navigated.slice(-3)).toEqual(['fix-5', 'fix-6', 'fix-1']);
  });

  it('keeps the boundary available for retry when loading adds no matches', async () => {
    let pageMatches = MATCHES.fix;
    const { controller, navigated, search, setMatches } = findBar({
      hasNextPage: () => true,
      loadNextPage: async () => {
        setMatches({ ...MATCHES, fix: pageMatches });
      },
    });
    controller.open();
    search('fix');
    controller.next();
    controller.next();
    controller.next();
    controller.next();
    await Promise.resolve();
    expect(controller.activeIndex()).toBe(4);
    expect(controller.canNext()).toBe(true);

    pageMatches = [...MATCHES.fix, 'fix-5'];
    controller.next();
    await Promise.resolve();
    expect(controller.activeIndex()).toBe(5);
    expect(navigated).toEqual(['fix-1', 'fix-2', 'fix-3', 'fix-4', 'fix-5']);
  });

  it.each(['previous', 'search', 'edit', 'close', 'dispose'] as const)(
    'does not advance on a late page after %s',
    async (action) => {
      let finishPage = () => {};
      const page = new Promise<void>((resolve) => {
        finishPage = resolve;
      });
      const { controller, navigated, search, setMatches } = findBar({
        hasNextPage: () => true,
        loadNextPage: () => page,
      });
      controller.open();
      search('fix');
      controller.next();
      controller.next();
      controller.next();
      controller.next();

      if (action === 'previous') controller.previous();
      if (action === 'search') search('fox');
      if (action === 'edit') controller.setQuery('fox');
      if (action === 'close') controller.close();
      if (action === 'dispose') dispose();
      const beforePage = [...navigated];
      const index = controller.activeIndex();
      setMatches({ ...MATCHES, fix: [...MATCHES.fix, 'fix-5'] });
      finishPage();
      await page;

      expect(navigated).toEqual(beforePage);
      expect(controller.activeIndex()).toBe(index);
    }
  );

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

  it('keeps the current match when the results change around it, or are gone for a moment', () => {
    const { controller, navigated, search, setMatches } = findBar();
    controller.open();
    search('fix');
    controller.next();

    setMatches({ ...MATCHES, fix: ['fix-0', ...MATCHES.fix] });
    expect(controller.activeIndex()).toBe(3);

    setMatches({ ...MATCHES, fix: [] });
    expect(controller.activeIndex()).toBe(0);
    setMatches({ ...MATCHES, fix: ['fix-0', ...MATCHES.fix] });
    expect(controller.activeIndex()).toBe(3);
    expect(navigated).toEqual(['fix-1', 'fix-2']);

    controller.next();
    expect(navigated).toEqual(['fix-1', 'fix-2', 'fix-3']);
  });

  it('moves to the first match when the bar is shown with results that came while it was hidden', () => {
    const { controller, navigated, search, derive, setMatches } = findBar();
    controller.open();
    setMatches({ ...MATCHES, fix: [] });
    search('fix');
    const field = { focus: () => {}, select: () => {}, contains: () => true };
    controller.setInputEl(field);
    controller.open();
    expect(controller.isOpen()).toBe(false);
    setMatches(MATCHES);
    expect(navigated).toEqual([]);

    controller.open();
    expect(navigated).toEqual(['fix-1']);
    controller.next();
    derive();
    controller.open();
    controller.open();
    expect(navigated).toEqual(['fix-1', 'fix-2']);
    expect(controller.activeIndex()).toBe(2);
  });
});

function keyEvent(
  overrides: Partial<FindReplaceKeyEvent>
): FindReplaceKeyEvent {
  return {
    key: '',
    code: '',
    metaKey: false,
    ctrlKey: false,
    altKey: false,
    shiftKey: false,
    isComposing: false,
    ...overrides,
  };
}

describe('resolveOfficeFindReplaceKey', () => {
  it('routes Enter and Shift+Enter by field and ignores IME composition', () => {
    expect(
      resolveOfficeFindReplaceKey(keyEvent({ key: 'Enter' }), 'find')
    ).toBe('next');
    expect(
      resolveOfficeFindReplaceKey(
        keyEvent({ key: 'Enter', shiftKey: true }),
        'find'
      )
    ).toBe('prev');
    expect(
      resolveOfficeFindReplaceKey(keyEvent({ key: 'Enter' }), 'replace')
    ).toBe('replace');
    expect(
      resolveOfficeFindReplaceKey(keyEvent({ key: 'Enter' }), 'bar')
    ).toBeUndefined();
    expect(
      resolveOfficeFindReplaceKey(
        keyEvent({ key: 'Enter', isComposing: true }),
        'find'
      )
    ).toBeUndefined();
    expect(
      resolveOfficeFindReplaceKey(
        keyEvent({ key: 'Enter', isComposing: true }),
        'replace'
      )
    ).toBeUndefined();
    expect(
      resolveOfficeFindReplaceKey(
        keyEvent({ key: 'Enter', keyCode: 229 }),
        'find'
      )
    ).toBeUndefined();
    expect(
      resolveOfficeFindReplaceKey(
        keyEvent({ key: 'Escape', isComposing: true }),
        'find'
      )
    ).toBeUndefined();
    expect(
      resolveOfficeFindReplaceKey(
        keyEvent({ key: 'Escape', keyCode: 229 }),
        'bar'
      )
    ).toBeUndefined();
  });

  it('handles Escape, Mod+F, and Mod+G while ignoring Alt-modified chords', () => {
    expect(
      resolveOfficeFindReplaceKey(keyEvent({ key: 'Escape' }), 'bar')
    ).toBe('close');
    expect(
      resolveOfficeFindReplaceKey(
        keyEvent({ code: 'KeyF', metaKey: true }),
        'bar'
      )
    ).toBe('focus-find');
    expect(
      resolveOfficeFindReplaceKey(
        keyEvent({ code: 'KeyF', ctrlKey: true, altKey: true }),
        'bar'
      )
    ).toBeUndefined();
    expect(
      resolveOfficeFindReplaceKey(
        keyEvent({ code: 'KeyG', ctrlKey: true }),
        'find'
      )
    ).toBe('next');
    expect(
      resolveOfficeFindReplaceKey(
        keyEvent({ code: 'KeyG', metaKey: true, shiftKey: true }),
        'replace'
      )
    ).toBe('prev');
  });
});
