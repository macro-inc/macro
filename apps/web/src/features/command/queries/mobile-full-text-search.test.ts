import { searchBrowseCases } from '@app/features/next-soup/core/search-browse-cases.fixtures';
import type { SearchOperatorLookup } from '@app/features/next-soup/core/search-operator-filters';
import type { CreateSearchStateOptions } from '@app/features/soup/search/create-search-state';
import { ThrownResultError } from '@core/util/result';
import type { EntityData } from '@entity';
import {
  firstPageRecord,
  recordedFirstPage,
} from '@queries/soup/graphql/first-page-golden';
import { createRoot, createSignal } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import {
  createMobileCategoryFullTextSearch,
  createMobileFullTextSearch,
  mobileSearchBrowseInput,
  mobileSearchQuery,
} from './mobile-full-text-search';

const capture = vi.hoisted(() => ({
  options: undefined as CreateSearchStateOptions | undefined,
  browse: undefined as
    | { request: () => unknown; options: () => { enabled: boolean } }
    | undefined,
  pending: false,
  serviceEnabled: true,
  serviceRows: [] as unknown[],
  serviceError: undefined as unknown,
  browseState: { isPending: false, isFetching: false },
}));
vi.mock('@app/features/soup/search', () => ({
  createSearchState: (options: CreateSearchStateOptions) => {
    capture.options = options;
    return {
      data: () => capture.serviceRows,
      isSettling: () => false,
      error: () => capture.serviceError,
      searchQuery: {
        get error() {
          return capture.serviceError;
        },
        get isPending() {
          return capture.pending;
        },
        get isEnabled() {
          return capture.serviceEnabled && (options.enabled?.() ?? true);
        },
      },
    };
  },
}));
vi.mock('@queries/soup/items', () => ({
  useSoupItemsQuery: (
    request: () => unknown,
    options: () => { enabled: boolean }
  ) => {
    capture.browse = { request, options };
    return capture.browseState;
  },
}));

afterEach(() => {
  capture.serviceError = undefined;
});

const LOOKUP: SearchOperatorLookup = {
  userId: 'macro|me@example.com',
  tags: () => [],
  inboxes: () => [],
  channels: () => [],
};

it('keeps an enabled initial query settling before it starts fetching', () => {
  createRoot((dispose) => {
    const [query, setQuery] = createSignal('teo');
    const search = createMobileFullTextSearch(query, () => LOOKUP);
    capture.pending = true;
    expect(search.isSettling()).toBe(true);
    capture.pending = false;
    expect(search.isSettling()).toBe(false);
    capture.pending = true;
    capture.serviceEnabled = false;
    expect(search.isSettling()).toBe(false);
    capture.serviceEnabled = true;
    setQuery('');
    expect(search.isSettling()).toBe(false);
    capture.pending = false;
    dispose();
  });
});

it('sends words with their operators, and lists operators alone through the feed', () => {
  createRoot((dispose) => {
    const [query, setQuery] = createSignal('type:task teo');
    createMobileFullTextSearch(query, () => LOOKUP);
    const options = capture.options!;
    expect(options.text()).toBe('type:task teo');
    expect(options.enabled?.()).toBe(true);
    expect(options.disableLocalSearch?.()).toBe(true);
    expect(capture.browse?.options().enabled).toBe(false);

    // The service refuses operators alone outside email.
    setQuery('assignee:me status:in_progress');
    expect(options.enabled?.()).toBe(false);
    expect(capture.browse?.options().enabled).toBe(true);
    expect(JSON.stringify(capture.browse?.request())).toContain(
      'me@example.com'
    );

    // The feed can't tell messages by sender: the service lists a sender alone.
    setQuery('type:channel from:me');
    expect(options.text()).toBe('type:channel from:me');
    expect(options.enabled?.()).toBe(true);
    expect(capture.browse?.options().enabled).toBe(false);

    setQuery('  ');
    expect(options.enabled?.()).toBe(false);
    expect(capture.browse?.options().enabled).toBe(false);
    dispose();
  });
});

it('keeps listed rows settled while an operator-only search refetches', () => {
  createRoot((dispose) => {
    const [query] = createSignal('assignee:me');
    const search = createMobileFullTextSearch(query, () => LOOKUP);
    Object.assign(capture.browseState, { isPending: true, isFetching: true });
    expect(search.isSettling()).toBe(true);
    Object.assign(capture.browseState, { isPending: false, isFetching: true });
    expect(search.isSettling()).toBe(false);
    Object.assign(capture.browseState, { isPending: false, isFetching: false });
    dispose();
  });
});

it("applies the opener's bound tag by id, beside a word and alone", () => {
  createRoot((dispose) => {
    const binding = {
      token: 'tag:"🎉"',
      tags: [{ propertyId: 'prop-1', optionId: 'opt-1' }],
    };
    const [query, setQuery] = createSignal('tag:"🎉" launch');
    createMobileFullTextSearch(
      query,
      () => LOOKUP,
      () => [binding]
    );
    const options = capture.options!;
    // The bound token goes with the request by id, not as a word.
    expect(options.text()).toBe('launch');
    expect(
      JSON.stringify(
        options.buildRequest({ query: 'launch', matchType: 'partial' })
      )
    ).toContain('opt-1');

    setQuery('tag:"🎉"');
    expect(options.enabled?.()).toBe(false);
    expect(capture.browse?.options().enabled).toBe(true);
    expect(JSON.stringify(capture.browse?.request())).toContain('opt-1');
    dispose();
  });
});

it('lists every tag group of operators alone through the feed', () => {
  createRoot((dispose) => {
    const tags: Record<string, string> = {
      finance: 'opt-finance',
      legal: 'opt-legal',
      q3: 'opt-q3',
    };
    const lookup: SearchOperatorLookup = {
      ...LOOKUP,
      tags: (name) => {
        const optionId = tags[name.toLowerCase()];
        return optionId ? [{ propertyId: 'prop-1', optionId }] : [];
      },
    };
    const [query] = createSignal('tag:finance OR tag:legal tag:q3');
    createMobileFullTextSearch(query, () => lookup);

    expect(capture.browse?.options().enabled).toBe(true);
    const body = JSON.stringify(capture.browse?.request());
    for (const optionId of Object.values(tags)) {
      expect(body).toContain(optionId);
    }
    dispose();
  });
});

it('keeps the channel messages the service found while the channel list is still loading', () => {
  createRoot((dispose) => {
    const message = {
      type: 'channel_message',
      id: 'channel-launch:message-1',
      channelId: 'channel-launch',
      channelName: 'Launch',
      channelType: 'public',
      messageId: 'message-1',
      target: { messageId: 'message-1' },
      senderId: 'macro|ana@example.com',
      content: 'budget',
      name: 'Launch',
      ownerId: '',
      createdAt: 1,
      updatedAt: 1,
    } as unknown as EntityData;
    const task = {
      type: 'document',
      id: 'task-1',
      name: 'budget',
      subType: { type: 'task' },
      fileType: 'md',
      ownerId: '',
      createdAt: 1,
      updatedAt: 1,
    } as unknown as EntityData;
    capture.serviceRows = [message, task];
    // LOOKUP knows no channel yet; the service resolved `launch` itself.
    // `in:` still keeps the results to the kinds it reaches.
    for (const typed of ['in:launch budget', 'in:#launch budget']) {
      const search = createMobileFullTextSearch(
        () => typed,
        () => LOOKUP
      );
      expect(search.data(), typed).toEqual([message]);
    }
    capture.serviceRows = [];
    dispose();
  });
});

it.each(Object.entries(searchBrowseCases()))(
  'sends the first page and input key browsing %s sent before',
  (text, operators) => {
    expect(
      firstPageRecord(mobileSearchBrowseInput(mobileSearchQuery(), operators))
    ).toEqual(recordedFirstPage(`search.mobile.${text}`));
  }
);

it('waits while the names an operator alone gives are still loading, then lists them', () => {
  createRoot((dispose) => {
    const [loaded, setLoaded] = createSignal(false);
    const lookup = (): SearchOperatorLookup => ({
      ...LOOKUP,
      tags: (name) =>
        loaded() && name === 'finance'
          ? [{ propertyId: 'prop-1', optionId: 'opt-finance' }]
          : [],
      pending: (kind) => kind === 'tag' && !loaded(),
    });
    const [query] = createSignal('tag:finance');
    const search = createMobileFullTextSearch(query, lookup);

    expect(capture.browse?.options().enabled, 'the list is not asked').toBe(
      false
    );
    expect(search.isSettling(), 'shown loading, not as nothing found').toBe(
      true
    );
    expect(search.data()).toEqual([]);

    setLoaded(true);
    expect(capture.browse?.options().enabled).toBe(true);
    expect(JSON.stringify(capture.browse?.request())).toContain('opt-finance');
    dispose();
  });
});

/** The service's refusal of operators or minus-words alone. */
const WANTS_A_WORD = new ThrownResultError([
  {
    code: 'OPERATORS_NEED_A_WORD',
    message: 'type a word to search for beside the operators',
  },
]);

it('holds back words a minus leaves out alone, and says it waits for a word', () => {
  createRoot((dispose) => {
    const [query, setQuery] = createSignal('-birds');
    const search = createMobileFullTextSearch(query, () => LOOKUP);
    const options = capture.options!;
    expect(options.enabled?.()).toBe(false);
    expect(capture.browse?.options().enabled).toBe(false);
    expect(search.waits()).toBe('left-out');

    setQuery('-birds -roadmap');
    expect(options.enabled?.()).toBe(false);
    expect(search.waits()).toBe('left-out');

    // Operators beside them don't list without a word either.
    setQuery('type:task -birds');
    expect(options.enabled?.()).toBe(false);
    expect(capture.browse?.options().enabled).toBe(false);
    expect(search.waits()).toBe('left-out');

    setQuery('birds -roadmap');
    expect(options.text()).toBe('birds -roadmap');
    expect(options.enabled?.()).toBe(true);
    expect(search.waits()).toBeUndefined();

    setQuery('');
    expect(search.waits()).toBeUndefined();
    dispose();
  });
});

it('says minus-words wait beside a tag named with several words', () => {
  createRoot((dispose) => {
    const lookup: SearchOperatorLookup = {
      ...LOOKUP,
      tags: (name) =>
        name.toLowerCase() === 'team offsite'
          ? [{ propertyId: 'tags', optionId: 'offsite' }]
          : [],
    };
    const [query] = createSignal('tag:team offsite -birds');
    const search = createMobileFullTextSearch(query, () => lookup);
    expect(capture.options?.enabled?.()).toBe(false);
    expect(search.waits()).toBe('left-out');
    dispose();
  });
});

it('waits rather than failing when the service refuses a search for want of a word', () => {
  createRoot((dispose) => {
    const [query] = createSignal('from:ana');
    const search = createMobileFullTextSearch(query, () => LOOKUP);
    expect(search.waits()).toBeUndefined();
    capture.serviceError = WANTS_A_WORD;
    expect(search.error()).toBeUndefined();
    expect(search.waits()).toBe('sender');
    dispose();
  });
});

it('reads a refused minus-word search as waiting without typed search', () => {
  createRoot((dispose) => {
    const [query] = createSignal('-birds');
    const search = createMobileCategoryFullTextSearch(query, () => 'all');
    expect(search.waits()).toBeUndefined();
    capture.serviceError = WANTS_A_WORD;
    expect(search.error()).toBeUndefined();
    expect(search.waits()).toBe('left-out');
    capture.serviceError = new Error('boom');
    expect(search.error()).toBe(capture.serviceError);
    expect(search.waits()).toBeUndefined();
    dispose();
  });
});

it('lists nothing for operators that match nothing, without reading the feed', () => {
  createRoot((dispose) => {
    const [query] = createSignal('type:pdf type:task');
    const search = createMobileFullTextSearch(query, () => LOOKUP);
    Object.assign(capture.browseState, { isPending: true, hasNextPage: true });
    expect(capture.options?.enabled?.()).toBe(false);
    expect(capture.browse?.options().enabled).toBe(false);
    expect(search.isSettling()).toBe(false);
    expect(search.hasNextPage()).toBe(false);
    expect(search.data()).toEqual([]);
    Object.assign(capture.browseState, {
      isPending: false,
      hasNextPage: undefined,
    });
    dispose();
  });
});

it('gives the search who is in its channels, and matches names without the operators', () => {
  createRoot((dispose) => {
    const members = {
      localPool: () => [],
      viewerId: () => 'macro|me@example.com',
      readChannelOutsideMembers: async () => new Map(),
    };
    const [query] = createSignal('type:channel ana lima');
    createMobileFullTextSearch(
      query,
      () => LOOKUP,
      () => [],
      members
    );
    const typed = capture.options!;
    createMobileCategoryFullTextSearch(query, () => 'all', members);
    const category = capture.options!;
    dispose();

    for (const options of [typed, category]) {
      expect(options.localPool).toBe(members.localPool);
      expect(options.viewerId).toBe(members.viewerId);
      expect(options.readChannelOutsideMembers).toBe(
        members.readChannelOutsideMembers
      );
    }
    expect(typed.text()).toBe('type:channel ana lima');
    expect(typed.nameText?.()).toBe('ana lima');
  });
});
