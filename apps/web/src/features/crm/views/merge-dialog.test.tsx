import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@solidjs/testing-library';
import {
  createEffect,
  createSignal,
  type JSX,
  on,
  type ParentProps,
} from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type {
  MergeAnswer,
  MergeBlock,
  MergeCandidate,
  MergeCommands,
  MergeConflict,
  MergeGroupedPerson,
  MergePeopleGroup,
  MergeRecordType,
  MergeReview,
} from '../core/merge';
import { MergeDialog } from './merge-dialog';

const fixture = vi.hoisted(() => ({
  commands: undefined as unknown as MergeCommands,
  commandsFor: undefined as MergeRecordType | undefined,
  suggestions: [] as {
    id: string;
    name: string;
    domains: { domain: string }[];
    teamId?: string;
  }[],
  people: [] as {
    id: string;
    name: string;
    email?: string | null;
    companyName?: string | null;
    teamId?: string;
  }[],
  /** Who else holds the first person's addresses, as the server answers. */
  sharing: [] as {
    id: string;
    name: string;
    email?: string | null;
    sharedAddresses: string[];
    companyName?: string | null;
  }[],
  /** The person each same-address read was for. */
  sharingFor: [] as (string | undefined)[],
  /** A same-address read still on its way, until this says otherwise. */
  sharingLoading: undefined as (() => boolean) | undefined,
  /** Quick Access as it changes, in place of `people`. */
  livePeople: undefined as
    | (() => {
        id: string;
        name: string;
        email?: string | null;
        teamId?: string;
      }[])
    | undefined,
  mobile: false,
  /** What the server finds for a typed search, beyond Quick Access. */
  searched: [] as {
    id: string;
    name: string;
    email?: string | null;
    teamId?: string;
  }[],
  companiesSearched: [] as {
    id: string;
    name: string;
    domains: { domain: string }[];
    teamId?: string;
  }[],
  searches: [] as string[],
  hasMore: false,
  /** A reactive stand-in for hasMore, for a list that runs out. */
  moreLeft: undefined as (() => boolean) | undefined,
  loadMore: vi.fn(async () => {}),
  searchError: undefined as unknown,
  retry: vi.fn(async () => {}),
  teamFailed: false,
  teamRefetch: vi.fn(async () => {}),
  /** Restoring an archived person; a test that restores answers it. */
  restore: vi.fn(async (_input: { contactId: string; hidden: boolean }) => {}),
  /** Whether each close's focus went where the dialog put it. */
  closeFocusTaken: [] as boolean[],
}));

// Records belong to the viewer's current team unless a test names another.
const inTeam = <T extends { teamId?: string }>(records: T[]) =>
  records.map((record) => ({ teamId: 'team-1', ...record }));

vi.mock('../context/crm-context', () => ({
  useCrmContext: () => ({
    createTeamSource: () => ({
      data: fixture.teamFailed
        ? undefined
        : { team: { id: 'team-1', crm_enabled: true }, members: [] },
      isPending: false,
      isError: fixture.teamFailed,
      refetch: fixture.teamRefetch,
    }),
    // The searches answer whatever the field holds, empty too: listing them
    // only while a search is typed is the dialog's job.
    createCompanySearch: () => ({
      companies: () => inTeam(fixture.companiesSearched),
      isLoading: () => false,
      hasMore: () => false,
      isLoadingMore: () => false,
      loadMore: async () => {},
      error: () => undefined,
      retry: async () => {},
    }),
    createMergeCommands: (recordType: MergeRecordType) => {
      fixture.commandsFor = recordType;
      return fixture.commands;
    },
    hideContact: () => ({
      isPending: false,
      mutate: () => {},
      mutateAsync: (input: { contactId: string; hidden: boolean }) =>
        fixture.restore(input),
    }),
    createPropertyValueLabel: () => (_property: string, value: unknown) =>
      (value as { value?: unknown } | null)?.value?.toString(),
    createCompanySuggestions: () => ({
      companies: () => inTeam(fixture.suggestions),
      query: { isLoading: false },
    }),
    createContactSuggestions: () => ({
      contacts: () => inTeam(fixture.livePeople?.() ?? fixture.people),
      query: { isLoading: false },
    }),
    createContactsSharingAddresses: (contactId: () => string | undefined) => ({
      contacts: () => {
        fixture.sharingFor.push(contactId());
        return fixture.sharingLoading?.() ? [] : fixture.sharing;
      },
      isLoading: () => fixture.sharingLoading?.() ?? false,
    }),
    createContactSearch: (search: () => string) => ({
      contacts: () => {
        fixture.searches.push(search());
        return inTeam(fixture.searched);
      },
      isLoading: () => false,
      hasMore: () => fixture.moreLeft?.() ?? fixture.hasMore,
      isLoadingMore: () => false,
      loadMore: fixture.loadMore,
      error: () => fixture.searchError,
      retry: fixture.retry,
    }),
  }),
}));
vi.mock('@core/component/EntityIcon', () => ({ EntityIcon: () => null }));
vi.mock('@core/mobile/isMobile', () => ({ isMobile: () => fixture.mobile }));
vi.mock('@core/mobile/isTouchDevice', () => ({ isTouchDevice: () => false }));
vi.mock('@ui/components/ActionDialogShell', () => {
  const Part = (props: ParentProps) => <div>{props.children}</div>;
  // The dialog keeps focus on its shell while nothing else can take it.
  const Shell = (
    props: ParentProps<{
      ref?: (element: HTMLDivElement) => void;
      tabIndex?: number;
    }>
  ) => (
    <div ref={props.ref} tabIndex={props.tabIndex}>
      {props.children}
    </div>
  );
  return {
    ActionDialogShell: Object.assign(Shell, {
      Body: Part,
      Header: Part,
      Title: (props: ParentProps) => <h2>{props.children}</h2>,
      Description: Part,
      Footer: Part,
    }),
  };
});
vi.mock('@ui', async () => {
  const { createContext, useContext } = await import('solid-js');
  const Group = createContext<{
    value: () => string | undefined;
    disabled: () => boolean;
    onChange: (value: string) => void;
  }>();
  const RadioGroup = Object.assign(
    (
      props: ParentProps<{
        value?: string;
        disabled?: boolean;
        onChange: (value: string) => void;
        'aria-label'?: string;
      }>
    ) => (
      <Group.Provider
        value={{
          value: () => props.value,
          disabled: () => props.disabled ?? false,
          onChange: props.onChange,
        }}
      >
        <div role="radiogroup" aria-label={props['aria-label']}>
          {props.children}
        </div>
      </Group.Provider>
    ),
    {
      Item: (props: ParentProps<{ value: string; disabled?: boolean }>) => {
        const group = useContext(Group)!;
        return (
          <label>
            <input
              type="radio"
              value={props.value}
              checked={group.value() === props.value}
              disabled={props.disabled || group.disabled()}
              onChange={() => group.onChange(props.value)}
            />
            {props.children}
          </label>
        );
      },
      ItemControl: () => null,
      ItemLabel: (props: ParentProps) => <span>{props.children}</span>,
    }
  );
  const Checkbox = Object.assign(
    (
      props: ParentProps<{
        checked: boolean;
        onChange: (checked: boolean) => void;
      }>
    ) => (
      <label>
        <input
          type="checkbox"
          checked={props.checked}
          onChange={(event) => props.onChange(event.currentTarget.checked)}
        />
        {props.children}
      </label>
    ),
    {
      Control: () => null,
      Label: (props: ParentProps) => <span>{props.children}</span>,
    }
  );
  return {
    Badge: (props: ParentProps) => <span>{props.children}</span>,
    Button: (props: JSX.ButtonHTMLAttributes<HTMLButtonElement>) => (
      <button type="button" {...props} />
    ),
    Card: Object.assign(
      (props: ParentProps) => <div data-card>{props.children}</div>,
      { Body: (props: ParentProps) => <div>{props.children}</div> }
    ),
    Checkbox,
    Dialog: (
      props: ParentProps<{
        open: boolean;
        onOpenChange?: (open: boolean) => void;
        onEscapeKeyDown?: (event: KeyboardEvent) => void;
        onCloseAutoFocus?: (event: Event) => void;
      }>
    ) => {
      // As Kobalte does once the content has gone: a handler that puts focus
      // somewhere itself cancels the default.
      createEffect(
        on(
          () => props.open,
          (now, was) => {
            if (!was || now) return;
            const event = new Event('closeautofocus', { cancelable: true });
            props.onCloseAutoFocus?.(event);
            fixture.closeFocusTaken.push(event.defaultPrevented);
          }
        )
      );
      // As Kobalte does: an Escape its handler doesn't cancel closes it.
      return (
        <div
          role="dialog"
          onKeyDown={(event) => {
            if (event.key !== 'Escape') return;
            props.onEscapeKeyDown?.(event);
            if (!event.defaultPrevented) props.onOpenChange?.(false);
          }}
        >
          {props.open && props.children}
        </div>
      );
    },
    InlineCheckbox: () => null,
    Input: (props: JSX.InputHTMLAttributes<HTMLInputElement>) => (
      <input {...props} />
    ),
    RadioGroup,
    Skeleton: {
      List: (props: { label: string }) => (
        <div role="status" aria-label={props.label} />
      ),
    },
    Spinner: () => <span data-spinner />,
  };
});

const KEPT = {
  id: 'kept',
  name: 'Kept Co',
  identifiers: ['kept.example.com'],
};
const OLD = { id: 'old', name: 'Old Co', identifiers: ['old.example.com'] };
/** What a finished merge announces: the records as its review named them. */
const MERGED = {
  survivor: { id: 'kept', name: 'Kept Co' },
  merged: [{ id: 'old', name: 'Old Co' }],
};

function review(overrides: Partial<MergeReview> = {}): MergeReview {
  return {
    revision: 'rev-1',
    survivor: { id: 'kept', name: 'Kept Co' },
    sources: [{ id: 'old', name: 'Old Co' }],
    identifiers: ['kept.example.com', 'old.example.com'],
    moves: {
      contacts: 2,
      pipelineEntries: 1,
      references: 0,
      discussionMessages: 3,
    },
    sharedPipelines: [{ pipelineId: 'p1', name: 'Deals', entriesAfter: 2 }],
    conflicts: [
      {
        propertyId: 'tier',
        propertyName: 'Tier',
        kept: { type: 'String', value: 'Gold' },
        dropped: [
          { recordId: 'old', value: { type: 'String', value: 'Silver' } },
        ],
      },
    ],
    emailSync: { survivorSyncs: true, keptOut: ['old.example.com'] },
    sharingRules: { teammates: 1, keepFits: true },
    blocked: null,
    ...overrides,
  };
}

let onMerged: ReturnType<
  typeof vi.fn<
    (merge: {
      survivor: { id: string; name: string };
      merged: { id: string; name: string }[];
    }) => void
  >
>;
let onOpenChange: ReturnType<typeof vi.fn<(open: boolean) => void>>;
let onClosedWhileHeld: ReturnType<typeof vi.fn<() => void>>;
let onClosedMergeFailed: ReturnType<typeof vi.fn<(message: string) => void>>;

beforeEach(() => {
  onMerged = vi.fn();
  onOpenChange = vi.fn();
  onClosedWhileHeld = vi.fn();
  onClosedMergeFailed = vi.fn();
  fixture.suggestions = [];
  fixture.people = [];
  fixture.sharing = [];
  fixture.sharingFor = [];
  fixture.sharingLoading = undefined;
  fixture.livePeople = undefined;
  fixture.mobile = false;
  // jsdom doesn't scroll; a row the keys highlight asks to.
  Element.prototype.scrollIntoView = () => {};
  fixture.searched = [];
  fixture.companiesSearched = [];
  fixture.searches = [];
  fixture.hasMore = false;
  fixture.moreLeft = undefined;
  fixture.loadMore.mockClear();
  fixture.searchError = undefined;
  fixture.retry.mockClear();
  fixture.teamFailed = false;
  fixture.teamRefetch.mockClear();
  fixture.commandsFor = undefined;
  fixture.restore = vi.fn(async () => {});
  fixture.closeFocusTaken = [];
});
afterEach(() => {
  vi.useRealTimers();
  cleanup();
  setOnline(true);
});

/** The browser's connectivity, as `navigator.onLine` and its events say. */
function setOnline(online: boolean) {
  Object.defineProperty(navigator, 'onLine', {
    configurable: true,
    get: () => online,
  });
  window.dispatchEvent(new Event(online ? 'online' : 'offline'));
}

/** Focus moves after the step renders. */
const settled = () => new Promise<void>((resolve) => queueMicrotask(resolve));

function open(
  records: MergeCandidate[] = [KEPT, OLD],
  recordType: MergeRecordType = 'company'
) {
  render(() => (
    <MergeDialog
      open
      onOpenChange={onOpenChange}
      recordType={recordType}
      records={records}
      onMerged={onMerged}
      onClosedWhileHeld={onClosedWhileHeld}
      onClosedMergeFailed={onClosedMergeFailed}
    />
  ));
}

async function reviewKeeping(name: string) {
  fireEvent.click(screen.getByRole('radio', { name: new RegExp(name) }));
  fireEvent.click(screen.getByRole('button', { name: 'Review merge' }));
  await screen.findByText(/This can’t be undone/);
}

it('reviews the merge into the company kept and commits that review', async () => {
  const commit = vi.fn(async () => ({
    ok: true as const,
    value: { survivorId: 'kept', mergedIds: ['old'] },
  }));
  fixture.commands = {
    review: vi.fn(async () => ({ ok: true as const, value: review() })),
    commit,
  };
  open();

  await reviewKeeping('Kept Co');

  expect(fixture.commands.review).toHaveBeenCalledWith({
    survivorId: 'kept',
    sourceIds: ['old'],
  });
  const text = document.body.textContent ?? '';
  expect(text).toContain('Merge into Kept Co');
  expect(text).toContain('2 people');
  expect(text).toContain('3 discussion messages');
  expect(text).toContain('Deals: 2 separate entries after the merge');
  expect(text).toContain('Gold');
  expect(text).toContain('Silver');
  expect(text).toContain('Mail from old.example.com stays out');
  expect(text).toContain('1 teammate shares mail from a company being merged.');
  expect(
    screen.getByRole('radio', { name: 'Keep sharing the same mail' })
  ).toHaveProperty('checked', true);

  fireEvent.click(screen.getByRole('button', { name: 'Merge 2 companies' }));
  await vi.waitFor(() => expect(onMerged).toHaveBeenCalled());
  expect(commit).toHaveBeenCalledWith(
    expect.objectContaining({
      survivorId: 'kept',
      sourceIds: ['old'],
      revision: 'rev-1',
      sharingRules: 'keep',
    }),
    expect.any(Function)
  );
  expect(onMerged).toHaveBeenCalledWith(MERGED);
  expect(onOpenChange).toHaveBeenCalledWith(false);
});

it('stops sharing when keeping it would not fit, and keeping can’t be chosen', async () => {
  const commit = vi.fn(async () => ({
    ok: true as const,
    value: { survivorId: 'kept', mergedIds: ['old'] },
  }));
  fixture.commands = {
    review: vi.fn(async () => ({
      ok: true as const,
      value: review({ sharingRules: { teammates: 2, keepFits: false } }),
    })),
    commit,
  };
  open();
  await reviewKeeping('Kept Co');

  const keep = screen.getByRole('radio', {
    name: 'Keep sharing the same mail',
  });
  expect(keep).toHaveProperty('disabled', true);
  expect(screen.getByRole('radio', { name: 'Stop sharing it' })).toHaveProperty(
    'checked',
    true
  );
  fireEvent.click(screen.getByRole('button', { name: 'Merge 2 companies' }));
  await vi.waitFor(() => expect(commit).toHaveBeenCalled());
  expect(commit).toHaveBeenCalledWith(
    expect.objectContaining({ sharingRules: 'stop' }),
    expect.any(Function)
  );
});

it('reviews again when the review went stale, and commits the new one under a new key', async () => {
  const reviews = [review(), review({ revision: 'rev-2' })];
  const commit = vi
    .fn()
    .mockResolvedValueOnce({
      ok: false,
      refusal: { code: 'merge_preview_stale' },
    })
    .mockResolvedValueOnce({
      ok: true,
      value: { survivorId: 'kept', mergedIds: ['old'] },
    });
  fixture.commands = {
    review: vi.fn(async () => ({ ok: true as const, value: reviews.shift()! })),
    commit,
  };
  open();
  await reviewKeeping('Kept Co');

  fireEvent.click(screen.getByRole('button', { name: 'Merge 2 companies' }));
  await screen.findByText(
    'Something changed since the review. Check it again.'
  );
  expect(onMerged).not.toHaveBeenCalled();

  fireEvent.click(screen.getByRole('button', { name: 'Merge 2 companies' }));
  await vi.waitFor(() => expect(onMerged).toHaveBeenCalled());
  const [first, second] = commit.mock.calls.map(([input]) => input);
  expect(second.revision).toBe('rev-2');
  expect(second.requestKey).not.toBe(first.requestKey);
});

it('lists people sharing an address, archived ones too, and offers no merge', async () => {
  fixture.commands = {
    review: vi.fn(async () => ({
      ok: true as const,
      value: review({
        blocked: {
          kind: 'same_address_people',
          people: [
            {
              contactId: 'c1',
              name: 'Pat',
              address: 'pat@old.example.com',
              recordId: 'old',
              archived: true,
            },
          ],
        },
      }),
    })),
    commit: vi.fn(),
  };
  open();
  fireEvent.click(screen.getByRole('radio', { name: /Kept Co/ }));
  fireEvent.click(screen.getByRole('button', { name: 'Review merge' }));

  await screen.findByText('Two people here have the same email address');
  expect(document.body.textContent).toContain(
    'Pat (pat@old.example.com) in Old Co'
  );
  expect(document.body.textContent).toContain('Archived');
  expect(screen.queryByRole('button', { name: /^Merge / })).toBeNull();
  expect(screen.getByRole('button', { name: 'Close' })).toBeTruthy();
});

const SAME_ADDRESS: MergeBlock = {
  kind: 'same_address_people',
  people: [
    {
      contactId: 'pat-kept',
      name: 'Pat Kept',
      address: 'pat@shared.example.com',
      recordId: 'kept',
      archived: false,
    },
    {
      contactId: 'pat-old',
      name: 'Pat Old',
      address: 'pat@shared.example.com',
      recordId: 'old',
      archived: false,
    },
  ],
};

const PAT_PAIR: MergeGroupedPerson[] = [
  {
    contactId: 'pat-kept',
    name: 'Pat Kept',
    companyId: 'kept',
    addresses: ['pat@shared.example.com'],
    archived: false,
  },
  {
    contactId: 'pat-old',
    name: 'Pat Old',
    companyId: 'old',
    addresses: ['pat@shared.example.com', 'pat@home.example.com'],
    archived: false,
  },
];

/**
 * A company review whose people share an address, keeping `keep`. The
 * group's people merge keeps the group's `keep` and merges everyone else in
 * the group into them.
 */
function sharedPeopleReview(
  keep: 'pat-kept' | 'pat-old',
  group: Partial<MergePeopleGroup> = {},
  conflicts: MergeConflict[] = []
): MergeReview {
  const people = group.people ?? PAT_PAIR;
  const kept = group.keep ?? keep;
  const name = (id: string) =>
    people.find((person) => person.contactId === id)?.name ?? id;
  return review({
    revision: `rev-${keep}`,
    sharingRules: null,
    blocked: SAME_ADDRESS,
    peopleMerges: {
      groups: [
        {
          addresses: ['pat@shared.example.com'],
          people,
          keep: kept,
          review: {
            survivor: { id: kept, name: name(kept) },
            sources: people
              .filter((person) => person.contactId !== kept)
              .map((person) => ({
                id: person.contactId,
                name: name(person.contactId),
              })),
            identifiers: ['pat@shared.example.com', 'pat@home.example.com'],
            moves: {
              contacts: 0,
              pipelineEntries: 1,
              references: 0,
              discussionMessages: 0,
            },
            sharedPipelines: [],
            conflicts,
            sharingRules: { teammates: 1, keepFits: true },
          },
          blocked: null,
          ...group,
        },
      ],
      maxGroups: 50,
    },
  });
}

it('merges the people the companies share an address with, keeping the one under the company kept', async () => {
  const commit = vi.fn(async () => ({
    ok: true as const,
    value: { survivorId: 'kept', mergedIds: ['old'] },
  }));
  fixture.commands = {
    review: vi.fn(async () => ({
      ok: true as const,
      value: sharedPeopleReview('pat-kept'),
    })),
    commit,
  };
  open();
  await reviewKeeping('Kept Co');

  expect(
    screen.getByRole('heading', {
      name: 'People in more than one of these companies',
    })
  ).toBeTruthy();
  const keep = screen.getByRole('radiogroup', {
    name: 'Person to keep for pat@shared.example.com',
  });
  expect(
    within(keep).getByRole('radio', { name: /Pat Kept in Kept Co/ })
  ).toHaveProperty('checked', true);
  expect(
    within(keep).getByRole('radio', { name: /Pat Old in Old Co/ })
  ).toBeTruthy();
  const text = document.body.textContent ?? '';
  expect(text).toContain('Moves to Pat Kept');
  expect(text).toContain('1 pipeline entry');
  expect(text).toContain('pat@home.example.com');
  expect(text).toContain('1 teammate shares mail from a person being merged.');
  expect(text).not.toContain('Two people here have the same email address');

  fireEvent.click(screen.getByRole('button', { name: 'Merge 2 companies' }));
  await vi.waitFor(() => expect(onMerged).toHaveBeenCalled());
  expect(commit).toHaveBeenCalledWith(
    expect.objectContaining({
      revision: 'rev-pat-kept',
      people: [
        {
          survivorId: 'pat-kept',
          sourceIds: ['pat-old'],
          sharingRules: 'keep',
        },
      ],
    }),
    expect.any(Function)
  );
});

it('reviews again in place when someone else is kept, and merges that review', async () => {
  let answer: (value: MergeAnswer<MergeReview>) => void = () => {};
  const reviewMerge = vi
    .fn<MergeCommands['review']>()
    .mockResolvedValueOnce({ ok: true, value: sharedPeopleReview('pat-kept') })
    .mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          answer = resolve;
        })
    );
  const commit = vi.fn(async () => ({
    ok: true as const,
    value: { survivorId: 'kept', mergedIds: ['old'] },
  }));
  fixture.commands = { review: reviewMerge, commit };
  open();
  await reviewKeeping('Kept Co');

  fireEvent.click(screen.getByRole('radio', { name: /Pat Old in Old Co/ }));
  expect(reviewMerge).toHaveBeenLastCalledWith({
    survivorId: 'kept',
    sourceIds: ['old'],
    keepPeople: ['pat-old'],
  });
  // The review stays on screen, the choice shows, and Merge waits for it.
  expect(
    screen.getByRole('radio', { name: /Pat Old in Old Co/ })
  ).toHaveProperty('checked', true);
  expect(
    screen.getByRole('button', { name: 'Merge 2 companies' })
  ).toHaveProperty('disabled', true);

  answer({ ok: true, value: sharedPeopleReview('pat-old') });
  await screen.findByText('Moves to Pat Old');
  fireEvent.click(screen.getByRole('radio', { name: 'Stop sharing it' }));
  const merge = screen.getByRole('button', { name: 'Merge 2 companies' });
  expect(merge).toHaveProperty('disabled', false);
  fireEvent.click(merge);
  await vi.waitFor(() => expect(commit).toHaveBeenCalled());
  expect(commit).toHaveBeenCalledWith(
    expect.objectContaining({
      revision: 'rev-pat-old',
      people: [
        {
          survivorId: 'pat-old',
          sourceIds: ['pat-kept'],
          sharingRules: 'stop',
        },
      ],
    }),
    expect.any(Function)
  );
});

it('asks to keep one person per group when a group grows between reviews', async () => {
  const pair = sharedPeopleReview('pat-kept').peopleMerges?.groups[0]?.people;
  const people = [
    ...(pair ?? []),
    {
      contactId: 'pat-new',
      name: 'Pat New',
      companyId: 'old',
      addresses: ['pat@shared.example.com'],
      archived: false,
    },
  ];
  const reviewMerge = vi
    .fn<MergeCommands['review']>()
    .mockResolvedValueOnce({ ok: true, value: sharedPeopleReview('pat-kept') })
    .mockResolvedValueOnce({
      ok: true,
      value: sharedPeopleReview('pat-old', { people }, [
        {
          propertyId: 'title',
          propertyName: 'Title',
          kept: 'Founder',
          dropped: [{ recordId: 'pat-new', value: 'Buyer' }],
        },
      ]),
    })
    .mockResolvedValue({
      ok: true,
      value: sharedPeopleReview('pat-old', { people, keep: 'pat-new' }),
    });
  fixture.commands = { review: reviewMerge, commit: vi.fn() };
  open();
  await reviewKeeping('Kept Co');

  fireEvent.click(screen.getByRole('radio', { name: /Pat Old in Old Co/ }));
  // Someone else was filed with the address meanwhile: the group grows.
  const grown = await screen.findByRole('radio', {
    name: /Pat New in Old Co/,
  });
  // The review that came back merges Pat New into Pat Old too.
  expect(screen.getByText('Title').parentElement?.textContent).toContain(
    'Pat New'
  );
  fireEvent.click(grown);
  expect(reviewMerge).toHaveBeenLastCalledWith({
    survivorId: 'kept',
    sourceIds: ['old'],
    keepPeople: ['pat-new'],
  });
});

it('keeps a group’s choice to stop sharing when the group grows between reviews', async () => {
  const pair = sharedPeopleReview('pat-kept').peopleMerges?.groups[0]?.people;
  const people = [
    ...(pair ?? []),
    {
      contactId: 'pat-new',
      name: 'Pat New',
      companyId: 'old',
      addresses: ['pat@shared.example.com'],
      archived: false,
    },
  ];
  const reviewMerge = vi
    .fn<MergeCommands['review']>()
    .mockResolvedValueOnce({ ok: true, value: sharedPeopleReview('pat-kept') })
    .mockResolvedValue({
      ok: true,
      value: sharedPeopleReview('pat-old', { people }),
    });
  const commit = vi.fn(async () => ({
    ok: true as const,
    value: { survivorId: 'kept', mergedIds: ['old'] },
  }));
  fixture.commands = { review: reviewMerge, commit };
  open();
  await reviewKeeping('Kept Co');

  fireEvent.click(screen.getByRole('radio', { name: 'Stop sharing it' }));
  // Someone else was filed with the address meanwhile: the group grows.
  fireEvent.click(screen.getByRole('radio', { name: /Pat Old in Old Co/ }));
  await screen.findByRole('radio', { name: /Pat New in Old Co/ });
  expect(screen.getByRole('radio', { name: 'Stop sharing it' })).toHaveProperty(
    'checked',
    true
  );

  const merge = screen.getByRole('button', { name: 'Merge 2 companies' });
  await vi.waitFor(() => expect(merge).toHaveProperty('disabled', false));
  fireEvent.click(merge);
  await vi.waitFor(() => expect(commit).toHaveBeenCalled());
  expect(commit).toHaveBeenCalledWith(
    expect.objectContaining({
      people: [
        {
          survivorId: 'pat-old',
          sourceIds: ['pat-kept', 'pat-new'],
          sharingRules: 'stop',
        },
      ],
    }),
    expect.any(Function)
  );
});

it('keeps the block for people who can’t be merged yet, and says why', async () => {
  fixture.commands = {
    review: vi.fn(async () => ({
      ok: true as const,
      value: sharedPeopleReview('pat-kept', {
        review: null,
        blocked: { kind: 'archived_people', contactIds: ['pat-old'] },
      }),
    })),
    commit: vi.fn(),
  };
  open();
  fireEvent.click(screen.getByRole('radio', { name: /Kept Co/ }));
  fireEvent.click(screen.getByRole('button', { name: 'Review merge' }));

  await screen.findByText('Two people here have the same email address');
  const text = document.body.textContent ?? '';
  expect(text).toContain('Restore Pat Old to merge them with these companies.');
  expect(text).not.toContain('Take one of them out of its company');
  expect(screen.queryByRole('button', { name: /^Merge / })).toBeNull();
});

it('says when more people share addresses than one merge takes', async () => {
  fixture.commands = {
    review: vi.fn(async () => ({
      ok: true as const,
      value: review({
        blocked: SAME_ADDRESS,
        peopleMerges: { groups: [], tooManyGroups: 51, maxGroups: 50 },
      }),
    })),
    commit: vi.fn(),
  };
  open();
  fireEvent.click(screen.getByRole('radio', { name: /Kept Co/ }));
  fireEvent.click(screen.getByRole('button', { name: 'Review merge' }));

  await screen.findByText(/51 groups of people share addresses/);
  expect(screen.queryByRole('button', { name: /^Merge / })).toBeNull();
});

it('reads a block this build doesn’t know as a generic refusal', async () => {
  fixture.commands = {
    review: vi.fn(async () => ({
      ok: true as const,
      value: review({ blocked: { kind: 'unknown' } }),
    })),
    commit: vi.fn(),
  };
  open();
  fireEvent.click(screen.getByRole('radio', { name: /Kept Co/ }));
  fireEvent.click(screen.getByRole('button', { name: 'Review merge' }));

  await screen.findByText('These companies can’t be merged yet');
  expect(screen.queryByRole('button', { name: /^Merge / })).toBeNull();
});

it('explains a refused review', async () => {
  fixture.commands = {
    review: vi.fn(async () => ({
      ok: false as const,
      refusal: { code: 'merge_permission_required' },
    })),
    commit: vi.fn(),
  };
  open();
  fireEvent.click(screen.getByRole('radio', { name: /Kept Co/ }));
  fireEvent.click(screen.getByRole('button', { name: 'Review merge' }));

  await screen.findByText('Only team admins and owners can merge companies.');
  expect(screen.queryByRole('button', { name: 'Try again' })).toBeNull();
  expect(screen.getByRole('button', { name: 'Close' })).toBeTruthy();
});

it('starting from one company, picks the others first', async () => {
  fixture.suggestions = [
    { id: 'kept', name: 'Kept Co', domains: [{ domain: 'kept.example.com' }] },
    {
      id: 'other',
      name: 'Other Co',
      domains: [{ domain: 'other.example.com' }],
    },
  ];
  fixture.commands = {
    review: vi.fn(async () => ({ ok: true as const, value: review() })),
    commit: vi.fn(),
  };
  open([OLD]);

  expect(screen.getByText('Merge with another company')).toBeTruthy();
  const continueButton = screen.getByRole('button', { name: 'Continue' });
  expect(continueButton).toHaveProperty('disabled', true);
  fireEvent.input(screen.getByLabelText('Search companies'), {
    target: { value: 'kept' },
  });
  expect(screen.queryByText('Other Co')).toBeNull();
  fireEvent.click(screen.getByRole('option'));
  fireEvent.click(screen.getByRole('button', { name: 'Continue' }));

  await reviewKeeping('Kept Co');
  expect(fixture.commands.review).toHaveBeenCalledWith({
    survivorId: 'kept',
    sourceIds: ['old'],
  });
});

it('commits the review it shows, even when an earlier review answers last', async () => {
  let answerFirst!: (value: { ok: true; value: MergeReview }) => void;
  const commit = vi.fn(async () => ({
    ok: true as const,
    value: { survivorId: 'old', mergedIds: ['kept'] },
  }));
  fixture.commands = {
    review: vi
      .fn()
      .mockImplementationOnce(
        () =>
          new Promise((resolve) => {
            answerFirst = resolve;
          })
      )
      .mockResolvedValueOnce({
        ok: true,
        value: review({
          revision: 'rev-old',
          survivor: { id: 'old', name: 'Old Co' },
          sources: [{ id: 'kept', name: 'Kept Co' }],
        }),
      }),
    commit,
  };
  open();

  fireEvent.click(screen.getByRole('radio', { name: /Kept Co/ }));
  fireEvent.click(screen.getByRole('button', { name: 'Review merge' }));
  fireEvent.click(screen.getByRole('button', { name: 'Back' }));
  await reviewKeeping('Old Co');
  answerFirst({ ok: true, value: review({ revision: 'rev-kept' }) });
  await Promise.resolve();

  fireEvent.click(screen.getByRole('button', { name: 'Merge 2 companies' }));
  await vi.waitFor(() => expect(commit).toHaveBeenCalled());
  expect(commit).toHaveBeenCalledWith(
    expect.objectContaining({
      survivorId: 'old',
      sourceIds: ['kept'],
      revision: 'rev-old',
    }),
    expect.any(Function)
  );
});

it('keeps the review after an unconfirmed commit and retries it under the same key', async () => {
  const commit = vi
    .fn()
    .mockResolvedValueOnce({
      ok: false,
      refusal: { code: 'merge_unconfirmed' },
    })
    .mockResolvedValueOnce({
      ok: true,
      value: { survivorId: 'kept', mergedIds: ['old'] },
    });
  fixture.commands = {
    review: vi.fn(async () => ({ ok: true as const, value: review() })),
    commit,
  };
  open();
  await reviewKeeping('Kept Co');

  fireEvent.click(screen.getByRole('button', { name: 'Merge 2 companies' }));
  await screen.findByText(
    'We couldn’t confirm the merge. Merge again to finish it; it won’t run twice.'
  );
  expect(fixture.commands.review).toHaveBeenCalledTimes(1);

  fireEvent.click(screen.getByRole('button', { name: 'Merge 2 companies' }));
  await vi.waitFor(() => expect(onMerged).toHaveBeenCalled());
  const [first, second] = commit.mock.calls.map(([input]) => input);
  expect(second.requestKey).toBe(first.requestKey);
});

it('doesn’t say nothing changed when a review gets no answer after an unconfirmed commit', async () => {
  const reviewed = vi
    .fn()
    .mockResolvedValueOnce({ ok: true, value: review() })
    .mockResolvedValueOnce({
      ok: false,
      refusal: { code: 'merge_unconfirmed' },
    });
  fixture.commands = {
    review: reviewed,
    commit: vi.fn(async () => ({
      ok: false as const,
      refusal: { code: 'merge_unconfirmed' },
    })),
  };
  open();
  await reviewKeeping('Kept Co');
  fireEvent.click(screen.getByRole('button', { name: 'Merge 2 companies' }));
  await screen.findByText(
    'We couldn’t confirm the merge. Merge again to finish it; it won’t run twice.'
  );

  // The first confirm may have merged, so this review can't promise nothing did.
  fireEvent.click(screen.getByRole('button', { name: 'Back' }));
  fireEvent.click(screen.getByRole('button', { name: 'Review merge' }));
  await screen.findByText('We couldn’t load the review. Try again.');
  expect(screen.queryByText('Nothing has changed.')).toBeNull();
  expect(screen.getByRole('button', { name: 'Try again' })).toBeTruthy();
});

it('keeps the review when merging’s availability couldn’t be checked, and merges on the next try', async () => {
  const commit = vi
    .fn()
    .mockResolvedValueOnce({
      ok: false,
      refusal: { code: 'merge_availability_unknown' },
    })
    .mockResolvedValueOnce({
      ok: true,
      value: { survivorId: 'kept', mergedIds: ['old'] },
    });
  fixture.commands = {
    review: vi.fn(async () => ({ ok: true as const, value: review() })),
    commit,
  };
  open();
  await reviewKeeping('Kept Co');

  fireEvent.click(screen.getByRole('button', { name: 'Merge 2 companies' }));
  await screen.findByText(
    'We couldn’t check whether merging is on for your team. Try again.'
  );
  expect(
    screen.queryByText('Merging companies isn’t available for your team yet.')
  ).toBeNull();
  expect(fixture.commands.review).toHaveBeenCalledTimes(1);

  fireEvent.click(screen.getByRole('button', { name: 'Merge 2 companies' }));
  await vi.waitFor(() => expect(onMerged).toHaveBeenCalled());
  expect(commit).toHaveBeenCalledTimes(2);
});

it('keeps saying a merge may have gone through when its retry can’t check availability', async () => {
  const commit = vi
    .fn()
    .mockResolvedValueOnce({
      ok: false,
      refusal: { code: 'merge_unconfirmed' },
    })
    .mockResolvedValueOnce({
      ok: false,
      refusal: { code: 'merge_availability_unknown' },
    })
    .mockResolvedValueOnce({
      ok: true,
      value: { survivorId: 'kept', mergedIds: ['old'] },
    });
  fixture.commands = {
    review: vi.fn(async () => ({ ok: true as const, value: review() })),
    commit,
  };
  open();
  await reviewKeeping('Kept Co');

  const unconfirmed =
    'We couldn’t confirm the merge. Merge again to finish it; it won’t run twice.';
  fireEvent.click(screen.getByRole('button', { name: 'Merge 2 companies' }));
  await screen.findByText(unconfirmed);
  fireEvent.click(screen.getByRole('button', { name: 'Merge 2 companies' }));
  await vi.waitFor(() => expect(commit).toHaveBeenCalledTimes(2));
  await screen.findByText(unconfirmed);
  expect(
    screen.queryByText(
      'We couldn’t check whether merging is on for your team. Try again.'
    )
  ).toBeNull();

  fireEvent.click(screen.getByRole('button', { name: 'Merge 2 companies' }));
  await vi.waitFor(() => expect(onMerged).toHaveBeenCalled());
  const keys = commit.mock.calls.map(([input]) => input.requestKey);
  expect(new Set(keys).size).toBe(1);
});

it('offers Try again when the review couldn’t check merging’s availability', async () => {
  const reviewed = vi
    .fn()
    .mockResolvedValueOnce({
      ok: false,
      refusal: { code: 'merge_availability_unknown' },
    })
    .mockResolvedValueOnce({ ok: true, value: review() });
  fixture.commands = { review: reviewed, commit: vi.fn() };
  open();
  fireEvent.click(screen.getByRole('radio', { name: /Kept Co/ }));
  fireEvent.click(screen.getByRole('button', { name: 'Review merge' }));

  await screen.findByText(
    'We couldn’t check whether merging is on for your team. Try again.'
  );
  fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
  await screen.findByRole('button', { name: 'Merge 2 companies' });
  expect(reviewed).toHaveBeenCalledTimes(2);
});

it('offers Try again when a review of companies gets no answer, and reviews again', async () => {
  const reviewed = vi
    .fn()
    .mockResolvedValueOnce({
      ok: false,
      refusal: { code: 'merge_unconfirmed' },
    })
    .mockResolvedValueOnce({ ok: true, value: review() });
  fixture.commands = { review: reviewed, commit: vi.fn() };
  open();
  fireEvent.click(screen.getByRole('radio', { name: /Kept Co/ }));
  fireEvent.click(screen.getByRole('button', { name: 'Review merge' }));

  await screen.findByText('We couldn’t load the review. Try again.');
  expect(screen.queryByText('These companies couldn’t be merged.')).toBeNull();
  expect(screen.getByText('Nothing has changed.')).toBeTruthy();
  expect(screen.queryByRole('button', { name: 'Close' })).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
  await screen.findByRole('button', { name: 'Merge 2 companies' });
  expect(reviewed).toHaveBeenCalledTimes(2);
});

it('retries an unconfirmed commit with the sharing choice it sent, which stays locked', async () => {
  const commit = vi
    .fn()
    .mockResolvedValueOnce({
      ok: false,
      refusal: { code: 'merge_unconfirmed' },
    })
    .mockResolvedValueOnce({
      ok: true,
      value: { survivorId: 'kept', mergedIds: ['old'] },
    });
  fixture.commands = {
    review: vi.fn(async () => ({ ok: true as const, value: review() })),
    commit,
  };
  open();
  await reviewKeeping('Kept Co');

  fireEvent.click(screen.getByRole('radio', { name: 'Stop sharing it' }));
  fireEvent.click(screen.getByRole('button', { name: 'Merge 2 companies' }));
  await screen.findByText(
    'We couldn’t confirm the merge. Merge again to finish it; it won’t run twice.'
  );
  const stop = screen.getByRole('radio', { name: 'Stop sharing it' });
  expect(stop).toHaveProperty('checked', true);
  expect(stop).toHaveProperty('disabled', true);

  fireEvent.click(screen.getByRole('button', { name: 'Merge 2 companies' }));
  await vi.waitFor(() => expect(onMerged).toHaveBeenCalled());
  const [first, second] = commit.mock.calls.map(([input]) => input);
  expect(first.sharingRules).toBe('stop');
  expect(second).toEqual(first);
});

const PAT = {
  id: 'pat',
  name: 'Pat Lee',
  identifiers: ['pat@acme.example.com'],
  company: 'Acme',
};
const PAT_L = {
  id: 'pat-l',
  name: 'Pat L.',
  identifiers: ['pat@home.example.com'],
  company: 'Acme',
};

function peopleReview(overrides: Partial<MergeReview> = {}): MergeReview {
  return review({
    survivor: { id: 'pat', name: 'Pat Lee' },
    sources: [{ id: 'pat-l', name: 'Pat L.' }],
    identifiers: ['pat@acme.example.com', 'pat@home.example.com'],
    moves: {
      contacts: 0,
      pipelineEntries: 1,
      references: 2,
      discussionMessages: 0,
    },
    sharedPipelines: [],
    conflicts: [],
    emailSync: { survivorSyncs: true, keptOut: [] },
    ...overrides,
  });
}

it('reviews a merge of people: their addresses, what moves, and who stays', async () => {
  const commit = vi.fn(async () => ({
    ok: true as const,
    value: { survivorId: 'pat', mergedIds: ['pat-l'] },
  }));
  fixture.commands = {
    review: vi.fn(async () => ({ ok: true as const, value: peopleReview() })),
    commit,
  };
  open([PAT, PAT_L], 'contact');
  expect(fixture.commandsFor).toBe('contact');
  expect(
    screen.getByRole('radiogroup', { name: 'Person to keep' })
  ).toBeTruthy();
  expect(document.body.textContent).toContain('pat@home.example.com · Acme');

  await reviewKeeping('Pat Lee');

  const text = document.body.textContent ?? '';
  expect(text).toContain('Merge into Pat Lee');
  expect(text).toContain('Pat L. goes away. Links to them open Pat Lee.');
  expect(text).toContain('Addresses');
  expect(text).toContain('pat@acme.example.com');
  expect(text).toContain('pat@home.example.com');
  expect(text).toContain('1 pipeline entry');
  expect(text).toContain('2 linked items');
  expect(text).not.toContain('Domains');
  expect(
    screen.queryByText(/^\d+ (person|people)$/),
    'people are the records merged, not what moves'
  ).toBeNull();
  expect(text).toContain('1 teammate shares mail from a person being merged.');

  fireEvent.click(screen.getByRole('button', { name: 'Merge 2 people' }));
  await vi.waitFor(() => expect(onMerged).toHaveBeenCalled());
  expect(commit).toHaveBeenCalledWith(
    expect.objectContaining({ survivorId: 'pat', sourceIds: ['pat-l'] }),
    expect.any(Function)
  );
});

it('shows the role a merge of people keeps beside the one it drops', async () => {
  fixture.commands = {
    review: vi.fn(async () => ({
      ok: true as const,
      value: peopleReview({
        roleConflict: {
          kept: 'Owner',
          dropped: [{ recordId: 'pat-l', role: 'Head of Sales' }],
        },
      }),
    })),
    commit: vi.fn(),
  };
  open([PAT, PAT_L], 'contact');
  await reviewKeeping('Pat Lee');

  const table = document.querySelector('[data-merge-conflicts]');
  expect(table?.textContent).toContain('Role');
  expect(table?.textContent).toContain('Owner');
  expect(table?.querySelector('s')?.textContent).toBe('Head of Sales');
  expect(table?.textContent).toContain('Pat L.');
});

it('says who a merge of people takes from another company, and offers the merge', async () => {
  fixture.commands = {
    review: vi.fn(async () => ({
      ok: true as const,
      value: peopleReview({
        sources: [
          {
            id: 'pat-l',
            name: 'Pat Lee',
            label: 'Pat Lee (pat@globex.example.com)',
          },
        ],
        leavingPeople: [
          {
            contactId: 'pat-l',
            name: 'Pat Lee',
            companyId: 'globex',
            companyName: 'Globex',
          },
        ],
      }),
    })),
    commit: vi.fn(),
  };
  open([PAT, PAT_L], 'contact');
  await reviewKeeping('Pat Lee');

  expect(document.body.textContent).toContain(
    'Pat Lee (pat@globex.example.com) leaves Globex'
  );
  expect(screen.getByRole('button', { name: 'Merge 2 people' })).toBeTruthy();
});

it('names a person leaving a company by what tells them apart, never by that company', async () => {
  fixture.commands = {
    review: vi.fn(async () => ({
      ok: true as const,
      value: peopleReview({
        survivor: { id: 'pat', name: 'Pat Lee', label: 'Pat Lee (Acme)' },
        sources: [{ id: 'pat-l', name: 'Pat Lee', label: 'Pat Lee (Beta)' }],
        leavingPeople: [
          {
            contactId: 'pat-l',
            name: 'Pat Lee',
            companyId: 'beta',
            companyName: 'Beta',
            label: 'Pat Lee',
          },
        ],
      }),
    })),
    commit: vi.fn(),
  };
  open([PAT, PAT_L], 'contact');
  await reviewKeeping('Pat Lee');

  const text = document.body.textContent ?? '';
  expect(text).toContain('Pat Lee leaves Beta');
  expect(text).not.toContain('Pat Lee (Beta) leaves Beta');
});

it('lists the people a merge would add back to their company, and offers no merge', async () => {
  fixture.commands = {
    review: vi.fn(async () => ({
      ok: true as const,
      value: peopleReview({
        blocked: {
          kind: 'different_companies',
          people: [
            {
              contactId: 'pat-l',
              name: null,
              companyId: 'globex',
              companyName: 'Globex',
            },
          ],
        },
      }),
    })),
    commit: vi.fn(),
  };
  open([PAT, PAT_L], 'contact');
  fireEvent.click(screen.getByRole('radio', { name: /Pat Lee/ }));
  fireEvent.click(screen.getByRole('button', { name: 'Review merge' }));

  await screen.findByText('Keep someone else');
  expect(document.body.textContent).toContain('Pat L. in Globex');
  expect(screen.queryByRole('button', { name: /^Merge / })).toBeNull();
  expect(screen.getByRole('button', { name: 'Close' })).toBeTruthy();
});

it('explains a refused merge of people in their words', async () => {
  fixture.commands = {
    review: vi.fn(async () => ({
      ok: false as const,
      refusal: { code: 'record_hidden' },
    })),
    commit: vi.fn(),
  };
  open([PAT, PAT_L], 'contact');
  fireEvent.click(screen.getByRole('radio', { name: /Pat Lee/ }));
  fireEvent.click(screen.getByRole('button', { name: 'Review merge' }));

  await screen.findByText(
    'One of these people is archived. Restore them first.'
  );
  expect(screen.queryByRole('button', { name: 'Try again' })).toBeNull();
});

it('offers Try again when a review of people gets no answer, and reviews again', async () => {
  const reviewed = vi
    .fn()
    .mockResolvedValueOnce({
      ok: false,
      refusal: { code: 'merge_unconfirmed' },
    })
    .mockResolvedValueOnce({ ok: true, value: peopleReview() });
  fixture.commands = { review: reviewed, commit: vi.fn() };
  open([PAT, PAT_L], 'contact');
  fireEvent.click(screen.getByRole('radio', { name: /Pat Lee/ }));
  fireEvent.click(screen.getByRole('button', { name: 'Review merge' }));

  await screen.findByText('We couldn’t load the review. Try again.');
  expect(screen.queryByText('These people couldn’t be merged.')).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
  await screen.findByRole('button', { name: 'Merge 2 people' });
  expect(reviewed).toHaveBeenCalledTimes(2);
});

it('starting from one person, finds the others by name, address or company', async () => {
  fixture.people = [
    {
      id: 'pat',
      name: 'Pat Lee',
      email: 'pat@acme.example.com',
      companyName: 'Acme',
    },
    {
      id: 'sam',
      name: 'Sam Doe',
      email: 'sam@globex.example.com',
      companyName: 'Initech',
    },
    // Without a name, a person is listed by their address, once.
    {
      id: 'anon',
      name: 'anon@acme.example.com',
      email: 'anon@acme.example.com',
    },
  ];
  fixture.commands = {
    review: vi.fn(async () => ({ ok: true as const, value: peopleReview() })),
    commit: vi.fn(),
  };
  open([PAT_L], 'contact');

  expect(screen.getByText('Merge with another person')).toBeTruthy();
  expect(
    screen.getByText(/^Choose the people who are the same as Pat L\./)
  ).toBeTruthy();
  expect(
    screen.getAllByText('anon@acme.example.com'),
    'the address isn’t repeated under it'
  ).toHaveLength(1);
  const search = screen.getByLabelText('Search people');
  // By company: no address names it.
  fireEvent.input(search, { target: { value: 'initech' } });
  expect(screen.queryByText('Pat Lee')).toBeNull();
  expect(screen.getByText('Sam Doe')).toBeTruthy();
  fireEvent.input(search, { target: { value: 'pat@acme' } });
  expect(screen.queryByText('Sam Doe')).toBeNull();
  fireEvent.click(screen.getByRole('option'));
  fireEvent.click(screen.getByRole('button', { name: 'Continue' }));

  await reviewKeeping('Pat Lee');
  expect(fixture.commands.review).toHaveBeenCalledWith({
    survivorId: 'pat',
    sourceIds: ['pat-l'],
  });
});

it('starting from one person, lists first the others who hold their address, which searches list once', async () => {
  // Quick Access and the search list one person per address: the first one.
  fixture.people = [
    {
      id: 'pat',
      name: 'Pat Lee',
      email: 'pat@acme.example.com',
      companyName: 'Acme',
    },
    {
      id: 'sam',
      name: 'Sam Doe',
      email: 'sam@globex.example.com',
      companyName: 'Initech',
    },
  ];
  fixture.searched = [
    { id: 'pat', name: 'Pat Lee', email: 'pat@acme.example.com' },
  ];
  fixture.sharing = [
    {
      id: 'pat-beta',
      name: 'Pat Lee',
      email: 'pat@acme.example.com',
      sharedAddresses: ['pat@acme.example.com'],
      companyName: 'Beta',
    },
    // Holds it as a further address: found by it all the same.
    {
      id: 'patrick',
      name: 'Patrick Lee',
      email: 'patrick@else.example.com',
      sharedAddresses: ['pat@acme.example.com'],
    },
  ];
  fixture.commands = {
    review: vi.fn(async () => ({ ok: true as const, value: peopleReview() })),
    commit: vi.fn(),
  };
  open([PAT], 'contact');

  expect(new Set(fixture.sharingFor)).toEqual(new Set(['pat']));
  const rows = () =>
    screen.getAllByRole('option').map((row) => row.textContent ?? '');
  expect(rows()[0]).toContain('pat@acme.example.com · Beta');
  expect(rows()).toHaveLength(3);
  const search = screen.getByLabelText('Search people');
  fireEvent.input(search, { target: { value: 'pat@acme' } });
  expect(rows()).toHaveLength(2);
  expect(rows()[0]).toContain('Beta');
  expect(rows()[1]).toContain('Patrick Lee');
  fireEvent.input(search, { target: { value: 'sam' } });
  expect(screen.queryByText(/· Beta/)).toBeNull();
  fireEvent.input(search, { target: { value: 'beta' } });
  fireEvent.click(screen.getByRole('option'));
  fireEvent.click(screen.getByRole('button', { name: 'Continue' }));

  // Both are Pat Lee; keep the one the merge started from.
  fireEvent.click(screen.getAllByRole('radio', { name: /Pat Lee/ })[0]!);
  fireEvent.click(screen.getByRole('button', { name: 'Review merge' }));
  await screen.findByText(/This can’t be undone/);
  expect(fixture.commands.review).toHaveBeenCalledWith({
    survivorId: 'pat',
    sourceIds: ['pat-beta'],
  });
});

it('shows the address a person shares, then their company, and still finds them by their others', async () => {
  fixture.sharing = [
    {
      id: 'pat-beta',
      name: 'Pat Lee',
      email: 'pat@beta.example.com',
      sharedAddresses: ['pat@acme.example.com'],
      companyName: 'Beta Partners',
    },
  ];
  fixture.commands = { review: vi.fn(), commit: vi.fn() };
  open([PAT], 'contact');

  const row = () => screen.getByRole('option', { name: /Pat Lee/ });
  expect(row().textContent).toContain('pat@acme.example.com · Beta Partners');
  expect(row().textContent).not.toContain('pat@beta.example.com');
  fireEvent.input(screen.getByLabelText('Search people'), {
    target: { value: 'pat@beta' },
  });
  expect(row().textContent).toContain('Beta Partners');
});

/** The people the same-address read finds answer after Quick Access does. */
function lateSharing() {
  const [loading, setLoading] = createSignal(true);
  fixture.sharingLoading = loading;
  fixture.people = [
    { id: 'sam', name: 'Sam Doe', email: 'sam@globex.example.com' },
  ];
  fixture.sharing = [
    {
      id: 'pat-beta',
      name: 'Pat Lee',
      email: 'pat@acme.example.com',
      sharedAddresses: ['pat@acme.example.com'],
      companyName: 'Beta',
    },
  ];
  fixture.commands = { review: vi.fn(), commit: vi.fn() };
  return () => setLoading(false);
}
const optionNames = () =>
  screen.getAllByRole('option').map((row) => row.textContent ?? '');

it('lists the people who share an address first even when they answer after Quick Access', () => {
  const answer = lateSharing();
  open([PAT], 'contact');

  expect(
    screen.queryAllByRole('option'),
    'no one is listed while the list could still move'
  ).toHaveLength(0);
  expect(screen.getByRole('status', { name: 'Loading options…' })).toBeTruthy();
  answer();
  expect(optionNames()).toEqual([
    expect.stringContaining('Beta'),
    expect.stringContaining('Sam Doe'),
  ]);
});

it('after waiting out a slow same-address read, adds the people it finds below the rows shown', () => {
  vi.useFakeTimers();
  const answer = lateSharing();
  open([PAT], 'contact');

  vi.advanceTimersByTime(1500);
  expect(optionNames()).toEqual([expect.stringContaining('Sam Doe')]);
  answer();
  expect(optionNames()).toEqual([
    expect.stringContaining('Sam Doe'),
    expect.stringContaining('Beta'),
  ]);
});

it('moves through the list with the arrow keys from the search, and Enter ticks the highlighted person', () => {
  fixture.people = [
    { id: 'pat', name: 'Pat Lee', email: 'pat@acme.example.com' },
    { id: 'sam', name: 'Sam Doe', email: 'sam@globex.example.com' },
  ];
  fixture.commands = { review: vi.fn(), commit: vi.fn() };
  open([PAT_L], 'contact');

  const search = screen.getByRole('combobox', { name: 'Search people' });
  const options = screen.getAllByRole('option');
  const highlighted = () => search.getAttribute('aria-activedescendant');
  expect(search.getAttribute('aria-expanded')).toBe('true');
  expect(search.getAttribute('aria-controls')).toBe(
    screen.getByRole('listbox').id
  );
  expect(highlighted()).toBe(options[0]!.id);
  fireEvent.keyDown(search, { key: 'j', ctrlKey: true });
  expect(highlighted()).toBe(options[1]!.id);
  fireEvent.keyDown(search, { key: 'ArrowUp' });
  expect(highlighted()).toBe(options[0]!.id);
  fireEvent.keyDown(search, { key: 'Enter', isComposing: true });
  expect(
    options[0]!.getAttribute('aria-selected'),
    'Enter that ends an IME composition ticks no one'
  ).toBe('false');
  fireEvent.keyDown(search, { key: 'ArrowDown' });
  expect(highlighted()).toBe(options[1]!.id);
  fireEvent.keyDown(search, { key: 'ArrowDown' });
  expect(highlighted(), 'past the last row it wraps to the first').toBe(
    options[0]!.id
  );
  fireEvent.keyDown(search, { key: 'ArrowUp' });
  expect(highlighted()).toBe(options[1]!.id);
  fireEvent.keyDown(search, { key: 'Enter' });
  expect(options[1]!.getAttribute('aria-selected')).toBe('true');
  expect(options[0]!.getAttribute('aria-selected')).toBe('false');
  expect(
    screen.getByRole('button', { name: 'Continue' }).hasAttribute('disabled')
  ).toBe(false);
  fireEvent.keyDown(search, { key: 'Enter' });
  expect(options[1]!.getAttribute('aria-selected')).toBe('false');
});

it('keeps the highlight on the person it was on when someone above leaves the list', () => {
  const [people, setPeople] = createSignal([
    { id: 'pat', name: 'Pat Lee', email: 'pat@acme.example.com' },
    { id: 'sam', name: 'Sam Doe', email: 'sam@globex.example.com' },
    { id: 'lee', name: 'Lee Roe', email: 'lee@initech.example.com' },
  ]);
  fixture.livePeople = people;
  fixture.commands = { review: vi.fn(), commit: vi.fn() };
  open([PAT_L], 'contact');

  const search = screen.getByRole('combobox');
  fireEvent.keyDown(search, { key: 'ArrowDown' });
  setPeople((current) => current.filter((person) => person.id !== 'pat'));
  fireEvent.keyDown(search, { key: 'Enter' });
  expect(
    screen
      .getByRole('option', { name: /Sam Doe/ })
      .getAttribute('aria-selected')
  ).toBe('true');
  expect(
    screen
      .getByRole('option', { name: /Lee Roe/ })
      .getAttribute('aria-selected')
  ).toBe('false');
});

it('on a phone, lists people as checkboxes to tap', () => {
  fixture.mobile = true;
  fixture.people = [
    { id: 'pat', name: 'Pat Lee', email: 'pat@acme.example.com' },
  ];
  fixture.commands = { review: vi.fn(), commit: vi.fn() };
  open([PAT_L], 'contact');

  expect(screen.queryByRole('combobox')).toBeNull();
  expect(screen.queryByRole('option')).toBeNull();
  fireEvent.click(screen.getByRole('checkbox'));
  expect(
    screen.getByRole('button', { name: 'Continue' }).hasAttribute('disabled')
  ).toBe(false);
});

it('goes back a step with Escape, as Back does, and closes only from the first', async () => {
  fixture.people = [
    { id: 'pat', name: 'Pat Lee', email: 'pat@acme.example.com' },
  ];
  fixture.commands = {
    review: vi.fn(async () => ({ ok: true as const, value: peopleReview() })),
    commit: vi.fn(),
  };
  open([PAT_L], 'contact');
  const pressEscape = () =>
    fireEvent.keyDown(screen.getByRole('dialog'), { key: 'Escape' });

  fireEvent.keyDown(screen.getByRole('combobox'), { key: 'Enter' });
  fireEvent.click(screen.getByRole('button', { name: 'Continue' }));
  fireEvent.keyDown(screen.getByRole('dialog'), {
    key: 'Escape',
    repeat: true,
  });
  expect(
    screen.getByRole('radiogroup'),
    'a held Escape doesn’t run on through the steps'
  ).toBeTruthy();
  pressEscape();
  expect(
    screen
      .getByRole('option', { name: /Pat Lee/ })
      .getAttribute('aria-selected'),
    'back on the list, with the person still ticked'
  ).toBe('true');
  fireEvent.click(screen.getByRole('button', { name: 'Continue' }));
  await reviewKeeping('Pat Lee');
  pressEscape();
  expect(screen.getByRole('radiogroup')).toBeTruthy();
  pressEscape();
  expect(screen.getByRole('combobox')).toBeTruthy();
  expect(onOpenChange).not.toHaveBeenCalled();
  pressEscape();
  expect(onOpenChange).toHaveBeenCalledWith(false);
  cleanup();

  onOpenChange.mockClear();
  open();
  pressEscape();
  expect(
    onOpenChange,
    'a merge of two records starts at the record to keep'
  ).toHaveBeenCalledWith(false);
});

it('finds a person beyond Quick Access through the server, and reads more pages', async () => {
  fixture.people = [
    { id: 'pat', name: 'Pat Lee', email: 'pat@acme.example.com' },
  ];
  fixture.searched = [
    { id: 'pat', name: 'Pat Lee', email: 'pat@acme.example.com' },
    { id: 'old-pat', name: 'Pat Leigh', email: 'pleigh@acme.example.com' },
    { id: 'other-pat', name: 'P. Leigh', email: 'pleigh@acme.example.com' },
  ];
  fixture.hasMore = true;
  fixture.commands = {
    review: vi.fn(async () => ({ ok: true as const, value: peopleReview() })),
    commit: vi.fn(),
  };
  open([PAT_L], 'contact');

  expect(screen.queryByText('Pat Leigh')).toBeNull();
  expect(
    screen.queryByRole('button', { name: 'Show more' }),
    'nothing to page before a search'
  ).toBeNull();
  fireEvent.input(screen.getByLabelText('Search people'), {
    target: { value: 'pat le' },
  });
  expect(fixture.searches).toContain('pat le');
  expect(
    screen.getAllByText('Pat Lee'),
    'a match in both is listed once'
  ).toHaveLength(1);
  expect(screen.getByText('Pat Leigh')).toBeTruthy();
  expect(
    screen.getByText('P. Leigh'),
    'two people holding one address both list'
  ).toBeTruthy();
  fireEvent.click(screen.getByRole('button', { name: 'Show more' }));
  expect(fixture.loadMore).toHaveBeenCalled();
});

it('says a failed search failed, with Retry, instead of no one matching', async () => {
  fixture.searchError = new Error('offline');
  fixture.commands = { review: vi.fn(), commit: vi.fn() };
  open([PAT_L], 'contact');

  fireEvent.input(screen.getByLabelText('Search people'), {
    target: { value: 'nobody cached' },
  });
  expect(screen.getByText('Couldn’t search people.')).toBeTruthy();
  expect(screen.queryByText('No other people match.')).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: 'Retry' }));
  expect(fixture.retry).toHaveBeenCalled();
});

it('keeps the matches it has when a later page fails, with Retry beside them', async () => {
  fixture.searched = [
    { id: 'old-pat', name: 'Pat Leigh', email: 'pleigh@acme.example.com' },
  ];
  fixture.searchError = new Error('next page failed');
  fixture.commands = { review: vi.fn(), commit: vi.fn() };
  open([PAT_L], 'contact');

  fireEvent.input(screen.getByLabelText('Search people'), {
    target: { value: 'pat le' },
  });
  expect(screen.getByText('Pat Leigh')).toBeTruthy();
  expect(screen.getByText('Couldn’t search people.')).toBeTruthy();
  fireEvent.click(screen.getByRole('button', { name: 'Retry' }));
  expect(fixture.retry).toHaveBeenCalled();
});

it('finds a company beyond Quick Access through the search service', async () => {
  fixture.suggestions = [
    { id: 'kept', name: 'Kept Co', domains: [{ domain: 'kept.example.com' }] },
  ];
  fixture.companiesSearched = [
    {
      id: 'older',
      name: 'Older Kept Co',
      domains: [{ domain: 'older-kept.example.com' }],
    },
  ];
  fixture.commands = { review: vi.fn(), commit: vi.fn() };
  open([OLD]);

  expect(screen.queryByText('Older Kept Co')).toBeNull();
  fireEvent.input(screen.getByLabelText('Search companies'), {
    target: { value: 'kept' },
  });
  expect(screen.getByText('Kept Co')).toBeTruthy();
  expect(screen.getByText('Older Kept Co')).toBeTruthy();
});

it('lists only the current team’s companies and people to merge with', async () => {
  fixture.suggestions = [
    { id: 'kept', name: 'Kept Co', domains: [{ domain: 'kept.example.com' }] },
    {
      id: 'theirs',
      name: 'Kept Co Elsewhere',
      domains: [{ domain: 'kept-elsewhere.example.com' }],
      teamId: 'team-2',
    },
  ];
  fixture.companiesSearched = [
    {
      id: 'theirs-older',
      name: 'Kept Co Abroad',
      domains: [{ domain: 'kept-abroad.example.com' }],
      teamId: 'team-2',
    },
  ];
  fixture.commands = { review: vi.fn(), commit: vi.fn() };
  open([OLD]);
  fireEvent.input(screen.getByLabelText('Search companies'), {
    target: { value: 'kept' },
  });
  expect(screen.getByText('Kept Co')).toBeTruthy();
  expect(screen.queryByText('Kept Co Elsewhere')).toBeNull();
  expect(screen.queryByText('Kept Co Abroad')).toBeNull();
  cleanup();

  fixture.people = [
    { id: 'pat', name: 'Pat Lee', email: 'pat@acme.example.com' },
    {
      id: 'their-pat',
      name: 'Pat Lane',
      email: 'plane@acme.example.com',
      teamId: 'team-2',
    },
  ];
  fixture.searched = [
    {
      id: 'their-other-pat',
      name: 'Pat Long',
      email: 'plong@acme.example.com',
      teamId: 'team-2',
    },
  ];
  open([PAT_L], 'contact');
  fireEvent.input(screen.getByLabelText('Search people'), {
    target: { value: 'pat' },
  });
  expect(screen.getByText('Pat Lee')).toBeTruthy();
  expect(screen.queryByText('Pat Lane')).toBeNull();
  expect(screen.queryByText('Pat Long')).toBeNull();
});

it('without the current team, lists no one and offers Retry for the team', async () => {
  fixture.teamFailed = true;
  fixture.suggestions = [
    { id: 'kept', name: 'Kept Co', domains: [{ domain: 'kept.example.com' }] },
  ];
  fixture.commands = { review: vi.fn(), commit: vi.fn() };
  open([OLD]);

  expect(screen.queryByText('Kept Co')).toBeNull();
  expect(screen.getByText('Couldn’t search companies.')).toBeTruthy();
  fireEvent.click(screen.getByRole('button', { name: 'Retry' }));
  expect(fixture.teamRefetch).toHaveBeenCalled();
  expect(fixture.retry).not.toHaveBeenCalled();
});

it('offers more pages, not "no matches", when a page held only other teams’ people', async () => {
  fixture.searched = [
    {
      id: 'their-pat',
      name: 'Pat Lane',
      email: 'plane@acme.example.com',
      teamId: 'team-2',
    },
  ];
  fixture.hasMore = true;
  fixture.commands = { review: vi.fn(), commit: vi.fn() };
  open([PAT_L], 'contact');

  fireEvent.input(screen.getByLabelText('Search people'), {
    target: { value: 'pat lane' },
  });
  expect(screen.queryByText('Pat Lane')).toBeNull();
  expect(screen.queryByText('No other people match.')).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: 'Show more' }));
  expect(fixture.loadMore).toHaveBeenCalled();
});

it('moves keyboard focus to each step’s main control as the steps change', async () => {
  fixture.suggestions = [
    { id: 'kept', name: 'Kept Co', domains: [{ domain: 'kept.example.com' }] },
  ];
  fixture.commands = {
    review: vi.fn(async () => ({ ok: true as const, value: review() })),
    commit: vi.fn(),
  };
  open([OLD]);
  fireEvent.click(screen.getByRole('option'));
  fireEvent.click(screen.getByRole('button', { name: 'Continue' }));
  await settled();
  // The record to keep: the first, while none is chosen.
  expect(document.activeElement).toBe(screen.getAllByRole('radio')[0]);

  fireEvent.click(screen.getByRole('radio', { name: /Kept Co/ }));
  fireEvent.click(screen.getByRole('button', { name: 'Review merge' }));
  await screen.findByRole('button', { name: 'Merge 2 companies' });
  await settled();
  // A ready review lands on Back, never on the merge itself.
  expect(document.activeElement).toBe(
    screen.getByRole('button', { name: 'Back' })
  );

  fireEvent.click(screen.getByRole('button', { name: 'Back' }));
  await settled();
  expect(document.activeElement).toBe(
    screen.getByRole('radio', { name: /Kept Co/ })
  );
  fireEvent.click(screen.getByRole('button', { name: 'Back' }));
  await settled();
  expect(document.activeElement).toBe(
    screen.getByLabelText('Search companies')
  );
});

it('moves focus to Try again when a review gets no answer, and to Close when it is refused', async () => {
  const reviewed = vi
    .fn()
    .mockResolvedValueOnce({
      ok: false,
      refusal: { code: 'merge_unconfirmed' },
    })
    .mockResolvedValueOnce({
      ok: false,
      refusal: { code: 'record_already_merged' },
    });
  fixture.commands = { review: reviewed, commit: vi.fn() };
  open();
  fireEvent.click(screen.getByRole('radio', { name: /Kept Co/ }));
  fireEvent.click(screen.getByRole('button', { name: 'Review merge' }));
  await screen.findByText('We couldn’t load the review. Try again.');
  await settled();
  const tryAgain = screen.getByRole('button', { name: 'Try again' });
  expect(document.activeElement).toBe(tryAgain);

  fireEvent.click(tryAgain);
  await screen.findByText(
    'One of these companies was already merged into another.'
  );
  await settled();
  expect(document.activeElement).toBe(
    screen.getByRole('button', { name: 'Close' })
  );
});

it('keeps focus in the dialog while a confirm runs, and puts it on Merge when the review stays for another try', async () => {
  let answer!: (value: { ok: false; refusal: { code: string } }) => void;
  fixture.commands = {
    review: vi.fn(async () => ({ ok: true as const, value: review() })),
    commit: vi.fn(
      () =>
        new Promise<{ ok: false; refusal: { code: string } }>((resolve) => {
          answer = resolve;
        })
    ),
  };
  open();
  await reviewKeeping('Kept Co');
  const merge = screen.getByRole('button', { name: 'Merge 2 companies' });
  fireEvent.click(merge);
  await settled();
  // The disabled confirm can't hold focus; the dialog does.
  expect(screen.getByRole('dialog').contains(document.activeElement)).toBe(
    true
  );
  expect(document.activeElement).not.toBe(document.body);

  answer({ ok: false, refusal: { code: 'merge_unconfirmed' } });
  await screen.findByText(
    'We couldn’t confirm the merge. Merge again to finish it; it won’t run twice.'
  );
  await settled();
  expect(document.activeElement).toBe(
    screen.getByRole('button', { name: 'Merge 2 companies' })
  );
});

it('while a confirm waits for the connection, says so and closes; the merge still runs once and is announced', async () => {
  let answer!: (value: {
    ok: true;
    value: { survivorId: string; mergedIds: string[] };
  }) => void;
  const commit = vi.fn(
    () =>
      new Promise<{
        ok: true;
        value: { survivorId: string; mergedIds: string[] };
      }>((resolve) => {
        answer = resolve;
      })
  );
  fixture.commands = {
    review: vi.fn(async () => ({ ok: true as const, value: review() })),
    commit,
  };
  open();
  await reviewKeeping('Kept Co');
  setOnline(false);
  fireEvent.click(screen.getByRole('button', { name: 'Merge 2 companies' }));

  await screen.findByText(
    'You’re offline. The merge finishes when you’re back online, and you can close this.'
  );
  expect(screen.queryByRole('button', { name: 'Back' })).toBeNull();
  // Escape closes as Close does while the held merge offers it.
  fireEvent.keyDown(screen.getByRole('dialog'), { key: 'Escape' });
  expect(onOpenChange).toHaveBeenCalledWith(false);
  expect(onClosedWhileHeld).toHaveBeenCalledOnce();

  setOnline(true);
  answer({ ok: true, value: { survivorId: 'kept', mergedIds: ['old'] } });
  await vi.waitFor(() => expect(onMerged).toHaveBeenCalledWith(MERGED));
  expect(commit).toHaveBeenCalledOnce();
  expect(onOpenChange).toHaveBeenCalledOnce();
  expect(onMerged).toHaveBeenCalledOnce();
});

it('blocks closing while a confirm runs online, as before', async () => {
  fixture.commands = {
    review: vi.fn(async () => ({ ok: true as const, value: review() })),
    commit: vi.fn(() => new Promise<never>(() => {})),
  };
  open();
  await reviewKeeping('Kept Co');
  fireEvent.click(screen.getByRole('button', { name: 'Merge 2 companies' }));
  await screen.findByRole('button', { name: 'Merging…' });
  expect(screen.queryByRole('button', { name: 'Close' })).toBeNull();
  expect(
    screen.getByRole('button', { name: 'Back' }).hasAttribute('disabled')
  ).toBe(true);
  fireEvent.keyDown(screen.getByRole('dialog'), { key: 'Escape' });
  expect(onOpenChange).not.toHaveBeenCalled();
  expect(screen.getByRole('button', { name: 'Merging…' })).toBeTruthy();
});

it('tells the person when a merge they closed while offline doesn’t finish', async () => {
  let answer!: (value: { ok: false; refusal: { code: string } }) => void;
  fixture.commands = {
    review: vi.fn(async () => ({ ok: true as const, value: review() })),
    commit: vi.fn(
      () =>
        new Promise<{ ok: false; refusal: { code: string } }>((resolve) => {
          answer = resolve;
        })
    ),
  };
  open();
  await reviewKeeping('Kept Co');
  setOnline(false);
  fireEvent.click(screen.getByRole('button', { name: 'Merge 2 companies' }));
  fireEvent.click(await screen.findByRole('button', { name: 'Close' }));

  setOnline(true);
  answer({ ok: false, refusal: { code: 'record_already_merged' } });
  await vi.waitFor(() =>
    expect(onClosedMergeFailed).toHaveBeenCalledWith(
      'The merge into Kept Co didn’t finish. One of these companies was already merged into another.'
    )
  );
  expect(onMerged).not.toHaveBeenCalled();
});

it.each([
  [
    'merge_unconfirmed',
    'We couldn’t confirm the merge into Kept Co. If they’re still listed separately, merge them again.',
  ],
  [
    'merge_preview_stale',
    'The merge into Kept Co didn’t finish. Something changed since the review. Start the merge again.',
  ],
])(
  'after closing, says what to do when the held merge answers %s',
  async (code, message) => {
    let answer!: (value: { ok: false; refusal: { code: string } }) => void;
    const reviewed = vi.fn(async () => ({
      ok: true as const,
      value: review(),
    }));
    fixture.commands = {
      review: reviewed,
      commit: vi.fn(
        () =>
          new Promise<{ ok: false; refusal: { code: string } }>((resolve) => {
            answer = resolve;
          })
      ),
    };
    open();
    await reviewKeeping('Kept Co');
    setOnline(false);
    fireEvent.click(screen.getByRole('button', { name: 'Merge 2 companies' }));
    fireEvent.click(await screen.findByRole('button', { name: 'Close' }));

    setOnline(true);
    answer({ ok: false, refusal: { code } });
    await vi.waitFor(() =>
      expect(onClosedMergeFailed).toHaveBeenCalledWith(message)
    );
    // Nobody sees a review now: a stale one isn't fetched again.
    expect(reviewed).toHaveBeenCalledOnce();
  }
);

it('back online with the dialog open, keeps Close until the merge answers, then finishes as usual', async () => {
  let answer!: (value: {
    ok: true;
    value: { survivorId: string; mergedIds: string[] };
  }) => void;
  fixture.commands = {
    review: vi.fn(async () => ({ ok: true as const, value: review() })),
    commit: vi.fn(
      () =>
        new Promise<{
          ok: true;
          value: { survivorId: string; mergedIds: string[] };
        }>((resolve) => {
          answer = resolve;
        })
    ),
  };
  open();
  await reviewKeeping('Kept Co');
  setOnline(false);
  fireEvent.click(screen.getByRole('button', { name: 'Merge 2 companies' }));
  await screen.findByRole('button', { name: 'Close' });

  // Reconnecting before the merge is sent takes nothing away.
  setOnline(true);
  expect(
    screen.queryByText(
      'You’re offline. The merge finishes when you’re back online, and you can close this.'
    )
  ).toBeNull();
  screen.getByText(
    'Sending the merge is taking longer than usual. It finishes on its own, and you can close this.'
  );
  expect(screen.getByRole('button', { name: 'Close' })).toBeTruthy();
  expect(screen.queryByRole('button', { name: 'Back' })).toBeNull();

  answer({ ok: true, value: { survivorId: 'kept', mergedIds: ['old'] } });
  await vi.waitFor(() => expect(onMerged).toHaveBeenCalledOnce());
  expect(onOpenChange).toHaveBeenCalledOnce();
  expect(onClosedWhileHeld).not.toHaveBeenCalled();
});

it('leaves focus alone when a review answers after the person went back', async () => {
  let answer!: (value: { ok: true; value: MergeReview }) => void;
  fixture.commands = {
    review: vi.fn(
      () =>
        new Promise<{ ok: true; value: MergeReview }>((resolve) => {
          answer = resolve;
        })
    ),
    commit: vi.fn(),
  };
  open();
  fireEvent.click(screen.getByRole('radio', { name: /Kept Co/ }));
  fireEvent.click(screen.getByRole('button', { name: 'Review merge' }));
  fireEvent.click(screen.getByRole('button', { name: 'Back' }));
  await settled();
  const reviewMerge = screen.getByRole('button', { name: 'Review merge' });
  reviewMerge.focus();

  answer({ ok: true, value: review() });
  await settled();
  await settled();
  expect(document.activeElement).toBe(reviewMerge);
});

it('returns focus to the search when Show more runs out of pages', async () => {
  const [more, setMore] = createSignal(true);
  fixture.moreLeft = more;
  fixture.loadMore.mockImplementationOnce(async () => {
    setMore(false);
  });
  fixture.commands = { review: vi.fn(), commit: vi.fn() };
  open([PAT_L], 'contact');
  fireEvent.input(screen.getByLabelText('Search people'), {
    target: { value: 'pat' },
  });
  const showMore = screen.getByRole('button', { name: 'Show more' });
  showMore.focus();
  fireEvent.click(showMore);

  await vi.waitFor(() =>
    expect(document.activeElement).toBe(screen.getByLabelText('Search people'))
  );
  expect(screen.queryByRole('button', { name: 'Show more' })).toBeNull();
});

/**
 * The dialog as the app shows it: it goes away once the merge closes it.
 * Returns what opens and closes it.
 */
function openClosable(
  records: MergeCandidate[],
  returnFocus: (keptId: string | undefined) => void
) {
  const [shown, setShown] = createSignal(true);
  render(() => (
    <MergeDialog
      open={shown()}
      onOpenChange={(next) => {
        onOpenChange(next);
        setShown(next);
      }}
      recordType="company"
      records={records}
      onMerged={onMerged}
      onClosedWhileHeld={onClosedWhileHeld}
      onClosedMergeFailed={onClosedMergeFailed}
      returnFocus={returnFocus}
    />
  ));
  return setShown;
}

it('after a merge, hands focus to the opener with the company kept', async () => {
  fixture.commands = {
    review: vi.fn(async () => ({ ok: true as const, value: review() })),
    commit: vi.fn(async () => ({
      ok: true as const,
      value: { survivorId: 'kept', mergedIds: ['old'] },
    })),
  };
  const returnFocus = vi.fn();
  // Opened from Old Co's row, which the merge takes away.
  openClosable([OLD, KEPT], returnFocus);
  await reviewKeeping('Kept Co');
  fireEvent.click(screen.getByRole('button', { name: 'Merge 2 companies' }));

  await vi.waitFor(() => expect(onOpenChange).toHaveBeenCalledWith(false));
  expect(returnFocus).toHaveBeenCalledExactlyOnceWith('kept');
  expect(fixture.closeFocusTaken).toEqual([true]);
});

it('closed without merging, hands focus to the opener with no company kept', () => {
  fixture.commands = {
    review: vi.fn(async () => ({ ok: true as const, value: review() })),
    commit: vi.fn(),
  };
  const returnFocus = vi.fn();
  openClosable([OLD], returnFocus);
  fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));

  // No record stays: the opener puts focus back on the row it came from.
  expect(returnFocus).toHaveBeenCalledExactlyOnceWith(undefined);
  expect(fixture.closeFocusTaken).toEqual([true]);
});

it('says so once a merge held online has waited a while, and closes; the merge still runs once', async () => {
  let held!: () => void;
  let answer!: (value: {
    ok: true;
    value: { survivorId: string; mergedIds: string[] };
  }) => void;
  const commit = vi.fn(
    (_input: unknown, onHeld?: () => void) =>
      new Promise<{
        ok: true;
        value: { survivorId: string; mergedIds: string[] };
      }>((resolve) => {
        held = onHeld!;
        answer = resolve;
      })
  );
  fixture.commands = {
    review: vi.fn(async () => ({ ok: true as const, value: review() })),
    commit,
  };
  open();
  await reviewKeeping('Kept Co');
  vi.useFakeTimers();
  fireEvent.click(screen.getByRole('button', { name: 'Merge 2 companies' }));
  held();

  vi.advanceTimersByTime(1999);
  expect(screen.queryByRole('button', { name: 'Close' })).toBeNull();
  expect(
    screen.getByRole('button', { name: 'Back' }).hasAttribute('disabled')
  ).toBe(true);

  vi.advanceTimersByTime(1);
  screen.getByText(
    'Sending the merge is taking longer than usual. It finishes on its own, and you can close this.'
  );
  expect(screen.queryByRole('button', { name: 'Back' })).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: 'Close' }));
  expect(onOpenChange).toHaveBeenCalledWith(false);
  expect(onClosedWhileHeld).toHaveBeenCalledOnce();
  vi.useRealTimers();

  answer({ ok: true, value: { survivorId: 'kept', mergedIds: ['old'] } });
  await vi.waitFor(() => expect(onMerged).toHaveBeenCalledWith(MERGED));
  expect(commit).toHaveBeenCalledOnce();
  expect(onOpenChange).toHaveBeenCalledOnce();
});

it('says nothing about a merge held only for a moment', async () => {
  let held!: () => void;
  let answer!: (value: {
    ok: true;
    value: { survivorId: string; mergedIds: string[] };
  }) => void;
  fixture.commands = {
    review: vi.fn(async () => ({ ok: true as const, value: review() })),
    commit: vi.fn(
      (_input: unknown, onHeld?: () => void) =>
        new Promise<{
          ok: true;
          value: { survivorId: string; mergedIds: string[] };
        }>((resolve) => {
          held = onHeld!;
          answer = resolve;
        })
    ),
  };
  open();
  await reviewKeeping('Kept Co');
  vi.useFakeTimers();
  fireEvent.click(screen.getByRole('button', { name: 'Merge 2 companies' }));
  held();
  vi.advanceTimersByTime(1500);
  answer({ ok: true, value: { survivorId: 'kept', mergedIds: ['old'] } });
  await vi.waitFor(() => expect(onMerged).toHaveBeenCalledOnce());
  vi.advanceTimersByTime(1000);

  expect(screen.queryByText(/taking longer than usual/)).toBeNull();
  expect(onClosedWhileHeld).not.toHaveBeenCalled();
});

/** A company review blocked until the archived among `people` are restored. */
const blockedOnArchived = (
  people: MergeGroupedPerson[],
  contactIds: string[]
) => ({
  ok: true as const,
  value: sharedPeopleReview('pat-kept', {
    people,
    review: null,
    blocked: { kind: 'archived_people', contactIds },
  }),
});

it('after a restore refused for some people, focuses Restore for them in the review that follows', async () => {
  const people: MergeGroupedPerson[] = [
    PAT_PAIR[0]!,
    { ...PAT_PAIR[1]!, archived: true },
    {
      contactId: 'pat-new',
      name: 'Pat New',
      companyId: 'old',
      addresses: ['pat@shared.example.com'],
      archived: true,
    },
  ];
  const reviewMerge = vi
    .fn()
    .mockResolvedValueOnce(blockedOnArchived(people, ['pat-old', 'pat-new']))
    .mockResolvedValueOnce(blockedOnArchived(people, ['pat-new']));
  fixture.commands = { review: reviewMerge, commit: vi.fn() };
  fixture.restore = vi.fn(async ({ contactId }) => {
    if (contactId === 'pat-new') throw new Error('refused');
  });
  open();
  fireEvent.click(screen.getByRole('radio', { name: /Kept Co/ }));
  fireEvent.click(screen.getByRole('button', { name: 'Review merge' }));
  fireEvent.click(
    await screen.findByRole('button', { name: 'Restore Pat Old and Pat New' })
  );

  await screen.findByText('Couldn’t restore Pat New. Try again.');
  const restore = await screen.findByRole('button', {
    name: 'Restore Pat New',
  });
  await vi.waitFor(() => expect(document.activeElement).toBe(restore));
  expect(reviewMerge).toHaveBeenCalledTimes(2);
});

it('drops a restore that answers after the dialog closed and opened again', async () => {
  const people: MergeGroupedPerson[] = [
    PAT_PAIR[0]!,
    { ...PAT_PAIR[1]!, archived: true },
  ];
  const reviewMerge = vi.fn(async () => blockedOnArchived(people, ['pat-old']));
  fixture.commands = { review: reviewMerge, commit: vi.fn() };
  let refuse!: () => void;
  fixture.restore = vi.fn(
    () =>
      new Promise<void>((_, reject) => {
        refuse = () => reject(new Error('refused'));
      })
  );
  const setShown = openClosable([KEPT, OLD], vi.fn());
  fireEvent.click(screen.getByRole('radio', { name: /Kept Co/ }));
  fireEvent.click(screen.getByRole('button', { name: 'Review merge' }));
  fireEvent.click(
    await screen.findByRole('button', { name: 'Restore Pat Old' })
  );
  await vi.waitFor(() => expect(fixture.restore).toHaveBeenCalledOnce());
  setShown(false);
  setShown(true);
  refuse();

  const restore = await screen.findByRole('button', {
    name: 'Restore Pat Old',
  });
  await vi.waitFor(() => expect(restore).toHaveProperty('disabled', false));
  expect(screen.queryByText(/Couldn’t restore/)).toBeNull();
  expect(reviewMerge).toHaveBeenCalledOnce();
});
