import type { EntityType } from '@service-properties/generated/schemas/entityType';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { createRoot, createSignal, type JSX } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { useDropdownSearch } from './PropertyOptionSelector';

const sources = vi.hoisted(() => ({
  emailBrowse: [] as boolean[],
  emailSearch: [] as boolean[],
  pinnedPeople: [] as boolean[],
  contactSearches: [] as string[],
  contactSearchDisabled: false,
  contactCopies: [] as ReturnType<typeof contactItem>[],
  contactError: undefined as Error | undefined,
  contactRetries: 0,
  companySearches: [] as string[],
  companyError: undefined as Error | undefined,
  companyRetries: 0,
  addCompanyPage: undefined as (() => void) | undefined,
  // The cache replays a search already on screen.
  refreshing: false,
  addProject: undefined as ((name: string) => void) | undefined,
  people: [] as { id: string; name: string; email: string }[],
  peopleModes: [] as (string | undefined)[],
}));

function companyEntity(id: string, name: string, domain: string) {
  return {
    type: 'crm_company',
    id,
    name,
    hidden: false,
    domains: [{ id: `${id}-domain`, companyId: id, domain }],
  };
}

function contactItem(
  id: string,
  name: string,
  email: string,
  sortTimestamp = 0
) {
  return {
    kind: 'entity',
    id,
    bucket: 'crm_contact',
    searchText: `${name} | ${email}`,
    sortTimestamp,
    timestamps: {},
    data: { type: 'crm_contact', id, name, email, hidden: false },
  };
}

// The search service matches companies Quick Access does not hold.
vi.mock('@app/features/crm/crm-search', async () => {
  const { createSignal } =
    await vi.importActual<typeof import('solid-js')>('solid-js');
  return {
    useCrmCompanySearchSource: (
      search: () => string,
      enabled: () => boolean
    ) => {
      const [pages, setPages] = createSignal(1);
      sources.addCompanyPage = () => setPages((count) => count + 1);
      return {
        companies: () => {
          if (!enabled()) return [];
          sources.companySearches.push(search());
          const loaded = [
            companyEntity(
              'company-old',
              'Northwind Traders',
              'northwind.example.com'
            ),
            ...(pages() > 1
              ? [
                  companyEntity(
                    'company-later',
                    'Northwind Logistics',
                    'northwind-logistics.example.com'
                  ),
                ]
              : []),
          ];
          return loaded.filter((company) =>
            `${company.name} | ${company.domains[0]?.domain}`
              .toLowerCase()
              .includes(search().toLowerCase())
          );
        },
        hasMore: () => false,
        isLoading: () => false,
        isLoadingMore: () => false,
        loadMore: async () => {},
        error: () => sources.companyError,
        retry: async () => {
          sources.companyRetries += 1;
        },
      };
    },
  };
});
// jsdom has no layout, so the virtualized list would render no rows.
vi.mock('virtua/solid', async () => {
  const { For } = await import('solid-js');
  return {
    Virtualizer: (props: {
      data: readonly unknown[];
      children: (item: unknown, index: () => number) => JSX.Element;
    }) => <For each={props.data}>{props.children}</For>,
  };
});
vi.mock('@app/lib/analytics/posthog', () => ({
  useFeatureFlag: () => () => ({ enabled: sources.contactSearchDisabled }),
}));
// The server's CRM contact search finds contacts Quick Access does not hold.
vi.mock('@app/features/crm/record-adapter', () => ({
  useCrmContactMentionSource: (
    search: () => string,
    enabled: () => boolean
  ) => {
    const matches = () => {
      if (!enabled()) return [];
      sources.contactSearches.push(search());
      return 'northwind support | support@northwind.example.com'.includes(
        search().toLowerCase()
      )
        ? [
            contactItem(
              'contact-old',
              'Northwind Support',
              'support@northwind.example.com',
              10
            ),
          ]
        : [];
    };
    return {
      entities: matches,
      hasMore: () => false,
      isLoading: () => false,
      isLoadingMore: () => false,
      loadMore: async () => {},
      error: () => sources.contactError,
      retry: async () => {
        sources.contactRetries += 1;
      },
    };
  },
}));

vi.mock('@core/context/user', () => ({
  useEmail: () => () => 'alice@example.com',
  useUserId: () => () => 'macro|alice@example.com',
}));
vi.mock('@core/user', () => ({
  emailToId: (email: string) => `macro|${email}`,
  getShownEmailFor: (id: string | undefined, email?: string) =>
    id?.startsWith('macro|') ? id.slice('macro|'.length) : email || undefined,
  useAugmentUserWithDmActivity: () => (user: unknown) => user,
  hasNoAccount: () => false,
  tryMacroId: (id: string) => (id.startsWith('macro|') ? id : undefined),
}));
vi.mock('@core/component/UserIcon', () => ({ UserIcon: () => <span /> }));
vi.mock('@queries/contacts/use-directory', () => ({
  usePinnedContactUsers: (_selected: unknown, enabled: () => boolean) => () => {
    sources.pinnedPeople.push(enabled());
    return enabled()
      ? [{ id: 'macro|pat@example.com', name: 'Pat', email: 'pat@example.com' }]
      : [];
  },
}));
// Quick Access holds the task; threads come from email's own browse list.
vi.mock('@core/context/quickAccess', async () => {
  const { createSignal } =
    await vi.importActual<typeof import('solid-js')>('solid-js');
  // Projects a later page lists.
  const [laterProjects, setLaterProjects] = createSignal<string[]>([]);
  sources.addProject = (name) => setLaterProjects((names) => [...names, name]);
  return {
    useQuickAccess: () => ({
      isLoading: () => false,
      useList: (options: {
        buckets: string[];
        peopleMode?: string;
        searchTerm?: () => string;
      }) => {
        if (options.buckets.includes('person')) {
          sources.peopleModes.push(options.peopleMode);
        }
        return {
          isLoading: () => sources.refreshing,
          isSearching: () => false,
          isLoadingMore: () => false,
          hasMore: () => false,
          error: () => undefined,
          windowKey: () => undefined,
          loadMore: async () => {},
          items: () =>
            options.buckets.includes('person')
              ? sources.people
                  .filter((person) => {
                    const q = (options.searchTerm?.() ?? '')
                      .trim()
                      .toLowerCase()
                      .replace(/^macro\|/, '');
                    return (
                      !q ||
                      person.name.toLowerCase().includes(q) ||
                      person.email.toLowerCase().includes(q)
                    );
                  })
                  .map((person) => ({
                    kind: 'user',
                    id: person.id,
                    bucket: 'person',
                    searchText: `${person.name} | ${person.email}`,
                    sortTimestamp: 0,
                    timestamps: {},
                    data: person,
                  }))
              : options.buckets.includes('crm_company')
                ? [
                    {
                      kind: 'entity',
                      id: 'company-recent',
                      bucket: 'crm_company',
                      searchText: 'Initech | initech.example.com',
                      sortTimestamp: 0,
                      timestamps: {},
                      data: companyEntity(
                        'company-recent',
                        'Initech',
                        'initech.example.com'
                      ),
                    },
                  ]
                : options.buckets.includes('crm_contact')
                  ? [
                      contactItem(
                        'contact-recent',
                        'Ada Recent',
                        'ada@example.com'
                      ),
                      ...sources.contactCopies,
                    ]
                  : options.buckets.includes('initiative')
                    ? [
                        ...laterProjects().map((name) => ({
                          kind: 'entity',
                          id: `project-${name}`,
                          bucket: 'initiative',
                          searchText: name,
                          sortTimestamp: 0,
                          timestamps: {},
                          data: {
                            type: 'initiative',
                            id: `project-${name}`,
                            name,
                          },
                        })),
                        {
                          kind: 'entity',
                          id: 'project-launch',
                          bucket: 'initiative',
                          searchText: 'Launch plan',
                          sortTimestamp: 0,
                          timestamps: {},
                          data: {
                            type: 'initiative',
                            id: 'project-launch',
                            name: 'Launch plan',
                          },
                        },
                      ]
                    : options.buckets.includes('task')
                      ? [
                          {
                            kind: 'task',
                            id: 'task-1',
                            data: {
                              type: 'document',
                              id: 'task-1',
                              name: 'Ship it',
                              subType: { type: 'task' },
                            },
                          },
                        ]
                      : [],
        };
      },
    }),
  };
});
vi.mock('@entity', () => ({
  Entity: {
    Icon: () => <span />,
    Title: (props: { entity: { name: string } }) => (
      <span>{props.entity.name}</span>
    ),
  },
  createEmailsInfiniteQuery: (
    _params: unknown,
    options: { disabled: () => boolean }
  ) => {
    sources.emailBrowse.push(!options.disabled());
    return {
      get data() {
        return options.disabled()
          ? []
          : [{ type: 'email', id: 'thread-1', name: 'Quarterly invoice' }];
      },
      isLoading: false,
      isPending: false,
    };
  },
}));
vi.mock('@queries/soup/search', () => ({
  validateSearchServiceText: (text: string) => text.length > 0,
  useSearchSoupQuery: (
    _request: unknown,
    options: () => { enabled: boolean }
  ) => {
    sources.emailSearch.push(options().enabled);
    return {
      get status() {
        return options().enabled ? 'success' : 'pending';
      },
      get data() {
        return options().enabled
          ? [{ type: 'email', id: 'thread-2', name: 'Invoice overdue' }]
          : undefined;
      },
      isFetching: false,
    };
  },
}));
vi.mock('@property/utils', () => ({ useSearchInputFocus: () => undefined }));

import { PropertyEntitySelector } from './PropertyEntitySelector';
import type { CreatedEntity } from './types';

afterEach(() => {
  cleanup();
  sources.emailBrowse.length = 0;
  sources.emailSearch.length = 0;
  sources.pinnedPeople.length = 0;
  sources.contactSearches.length = 0;
  sources.contactSearchDisabled = false;
  sources.contactCopies.length = 0;
  sources.contactError = undefined;
  sources.contactRetries = 0;
  sources.companySearches.length = 0;
  sources.companyError = undefined;
  sources.companyRetries = 0;
  sources.addCompanyPage = undefined;
  sources.refreshing = false;
  sources.people.length = 0;
  sources.peopleModes.length = 0;
});

function renderSelector(
  specificEntityType: EntityType | EntityType[],
  excludedIds: string[] = []
) {
  render(() => (
    <PropertyEntitySelector
      config={{
        isMultiSelect: false,
        specificEntityType,
        placeholder: 'Find',
        excludedIds: () => new Set(excludedIds),
      }}
      selectedOptions={() => new Set()}
      setSelectedOptions={() => {}}
    />
  ));
}

describe('dropdown header action navigation', () => {
  it('reaches the header by arrows without shifting numeric option shortcuts', () => {
    const select = vi.fn();
    const [count, setCount] = createSignal(10);
    let dispose = () => {};
    const dropdown = createRoot((cleanup) => {
      dispose = cleanup;
      return useDropdownSearch({
        itemCount: count,
        numericItemCount: () => 9,
        onSelect: select,
        onClose: () => {},
      });
    });
    try {
      expect(dropdown.shouldShowHotkeys()).toBe(true);
      dropdown.handleKeyDown(new KeyboardEvent('keydown', { key: 'ArrowUp' }));
      expect(dropdown.selectedIndex()).toBe(9);
      dropdown.handleKeyDown(new KeyboardEvent('keydown', { key: 'Enter' }));
      expect(select.mock.calls.map(([index]) => index)).toEqual([9]);
      dropdown.handleKeyDown(new KeyboardEvent('keydown', { key: '8' }));
      expect(select.mock.calls.map(([index]) => index)).toEqual([9, 8]);
      dropdown.handleKeyDown(new KeyboardEvent('keydown', { key: '9' }));
      expect(select).toHaveBeenCalledTimes(2);
      dropdown.handleKeyDown(
        new KeyboardEvent('keydown', { key: 'ArrowDown' })
      );
      expect(dropdown.selectedIndex()).toBe(0);
      dropdown.handleKeyDown(new KeyboardEvent('keydown', { key: 'ArrowUp' }));
      setCount(9);
      expect(dropdown.selectedIndex()).toBe(8);
    } finally {
      dispose();
    }
  });
});

describe('explicit row highlight intent', () => {
  it('ignores the initial highlight and clears intent when the search changes', () => {
    Element.prototype.scrollIntoView = () => {};
    const highlighted: (string | undefined)[] = [];
    render(() => (
      <PropertyEntitySelector
        config={{
          isMultiSelect: false,
          specificEntityType: 'TASK',
          placeholder: 'Find',
        }}
        selectedOptions={() => new Set()}
        setSelectedOptions={() => {}}
        onHighlightedEntity={(entity) => highlighted.push(entity?.id)}
      />
    ));

    expect(highlighted).not.toContain('task-1');
    fireEvent.mouseEnter(
      screen.getByText('Ship it').closest('[data-entity-index]')!
    );
    expect(highlighted.at(-1)).toBe('task-1');
    fireEvent.mouseOut(screen.getByText('Ship it'), {
      relatedTarget: screen.getByText('Ship it').parentElement,
    });
    expect(highlighted.at(-1)).toBe('task-1');
    fireEvent.mouseOut(
      screen.getByText('Ship it').closest('[data-entity-index]')!,
      { relatedTarget: screen.getByPlaceholderText('Find') }
    );
    expect(highlighted.at(-1)).toBeUndefined();

    fireEvent.input(screen.getByPlaceholderText('Find'), {
      target: { value: 'Ship' },
    });
    expect(highlighted.at(-1)).toBeUndefined();

    fireEvent.keyDown(screen.getByPlaceholderText('Find'), {
      key: 'ArrowDown',
    });
    expect(highlighted.at(-1)).toBe('task-1');
    fireEvent.mouseOut(
      screen.getByText('Ship it').closest('[data-entity-index]')!,
      { relatedTarget: screen.getByPlaceholderText('Find') }
    );
    expect(highlighted.at(-1)).toBe('task-1');
  });
});

describe('an entity selector limited to several kinds', () => {
  it('browses and searches email threads when they are one of them', async () => {
    renderSelector(['TASK', 'THREAD']);
    expect(await screen.findByText('Ship it')).toBeTruthy();
    expect(screen.getByText('Quarterly invoice')).toBeTruthy();
    expect(sources.emailBrowse).toContain(true);
    expect(sources.emailSearch).toContain(true);

    fireEvent.input(screen.getByPlaceholderText('Find'), {
      target: { value: 'invoice' },
    });
    await waitFor(() =>
      expect(screen.getByText('Invoice overdue')).toBeTruthy()
    );
  });

  it('leaves email alone when threads are not among them', async () => {
    renderSelector(['TASK', 'CHANNEL']);
    expect(await screen.findByText('Ship it')).toBeTruthy();
    expect(screen.queryByText('Quarterly invoice')).toBeNull();
    expect(sources.emailBrowse).not.toContain(true);
    expect(sources.emailSearch).not.toContain(true);
  });

  it('offers pinned people when people are one of them', async () => {
    renderSelector(['TASK', 'USER']);
    expect(await screen.findByText('Pat')).toBeTruthy();
    expect(sources.pinnedPeople).toContain(true);
  });
});

describe('a contact selector', () => {
  const type = (value: string) =>
    fireEvent.input(screen.getByPlaceholderText('Find'), {
      target: { value },
    });

  it('lists recent contacts without searching the server', async () => {
    renderSelector('CONTACT');
    expect(await screen.findByText('Ada Recent')).toBeTruthy();
    expect(sources.contactSearches).toEqual([]);
  });

  it('finds a contact Quick Access does not hold by email, part of it, or name', async () => {
    renderSelector('CONTACT');
    await screen.findByText('Ada Recent');
    for (const query of [
      'support@northwind.example.com',
      'support@north',
      'northwind.example.com',
      'Northwind',
    ]) {
      type(query);
      expect(await screen.findByText('Northwind Support')).toBeTruthy();
      expect(screen.queryByText('No contacts found')).toBeNull();
    }
    expect(sources.contactSearches).toContain('support@northwind.example.com');
  });

  it('keeps an eligible record when an excluded one shares its email', async () => {
    sources.contactCopies.push(
      contactItem(
        'contact-copy',
        'Northwind Support',
        'support@northwind.example.com'
      )
    );
    renderSelector('CONTACT', ['contact-old']);
    await screen.findByText('Ada Recent');
    type('support@northwind.example.com');
    await waitFor(() =>
      expect(sources.contactSearches).toContain('support@northwind.example.com')
    );
    expect(await screen.findByText('Northwind Support')).toBeTruthy();
  });

  it('offers Retry when a server contact page fails', async () => {
    sources.contactError = new Error('contact page failed');
    renderSelector('CONTACT');
    await screen.findByText('Ada Recent');
    type('northwind');
    fireEvent.click(await screen.findByRole('button', { name: /retry/i }));
    await waitFor(() => expect(sources.contactRetries).toBe(1));
  });

  it('leaves the server alone when contact search is switched off', async () => {
    sources.contactSearchDisabled = true;
    renderSelector('CONTACT');
    await screen.findByText('Ada Recent');
    type('support@northwind.example.com');
    expect(await screen.findByText('No contacts found')).toBeTruthy();
    await new Promise((resolve) => setTimeout(resolve, 400));
    expect(screen.queryByText('Northwind Support')).toBeNull();
    expect(sources.contactSearches).toEqual([]);
  });
});

describe('a company selector', () => {
  const type = (value: string) =>
    fireEvent.input(screen.getByPlaceholderText('Find'), {
      target: { value },
    });

  it('lists recent companies without searching the server', async () => {
    renderSelector('COMPANY');
    expect(await screen.findByText('Initech')).toBeTruthy();
    expect(sources.companySearches).toEqual([]);
  });

  it('finds a company Quick Access does not hold by name or domain', async () => {
    renderSelector('COMPANY');
    await screen.findByText('Initech');
    for (const query of ['Northwind', 'northwind.example.com', 'wind.exa']) {
      type(query);
      await waitFor(() =>
        expect(sources.companySearches).toContain(query.toLowerCase())
      );
      expect(await screen.findByText('Northwind Traders')).toBeTruthy();
      expect(screen.queryByText('No companies found')).toBeNull();
    }
  });

  it('finds a recent company by its domain', async () => {
    renderSelector('COMPANY');
    await screen.findByText('Initech');
    type('initech.example');
    await waitFor(() =>
      expect(sources.companySearches).toContain('initech.example')
    );
    expect(screen.getByText('Initech')).toBeTruthy();
  });

  it('keeps listed server rows mounted when another page arrives', async () => {
    renderSelector('COMPANY');
    await screen.findByText('Initech');
    type('northwind');
    const row = (await screen.findByText('Northwind Traders')).closest(
      '[data-entity-index]'
    );
    sources.addCompanyPage?.();
    expect(await screen.findByText('Northwind Logistics')).toBeTruthy();
    expect(row?.isConnected).toBe(true);
  });

  it('offers Retry when a server company page fails', async () => {
    sources.companyError = new Error('company page failed');
    renderSelector('COMPANY');
    await screen.findByText('Initech');
    type('northwind');
    fireEvent.click(await screen.findByRole('button', { name: /retry/i }));
    await waitFor(() => expect(sources.companyRetries).toBe(1));
  });
});

describe('a selector that can create what it lists', () => {
  function renderCreatingSelector(
    createNamed: (name: string) => Promise<CreatedEntity | undefined>
  ) {
    const events: string[] = [];
    const setSelectedOptions = vi.fn();
    render(() => (
      <PropertyEntitySelector
        config={{
          isMultiSelect: false,
          specificEntityType: 'INITIATIVE',
          placeholder: 'Change project...',
          creation: {
            label: () => 'New project',
            namedLabel: (name) => `Create project “${name}”`,
            createNamed,
            openComposer: () => events.push('composer'),
          },
        }}
        selectedOptions={() => new Set()}
        setSelectedOptions={setSelectedOptions}
        onClose={() => events.push('close')}
      />
    ));
    return { events, setSelectedOptions };
  }

  it('closes and opens the composer from New project with nothing typed', async () => {
    const { events } = renderCreatingSelector(async () => undefined);
    expect(await screen.findByText('Launch plan')).toBeTruthy();

    fireEvent.click(screen.getByText('New project'));

    expect(events).toEqual(['close', 'composer']);
  });

  it('creates a typed name no project has and selects it', async () => {
    const createNamed = vi.fn(async (name: string) => ({
      id: 'project-new',
      entity_type: 'INITIATIVE' as const,
      name,
    }));
    const { events, setSelectedOptions } = renderCreatingSelector(createNamed);
    const search = screen.getByPlaceholderText('Change project...');

    fireEvent.input(search, { target: { value: 'Roadmap' } });
    expect(await screen.findByText('Create project “Roadmap”')).toBeTruthy();
    fireEvent.keyDown(search, { key: 'Enter' });

    await waitFor(() => expect(events).toEqual(['close']));
    expect(createNamed).toHaveBeenCalledWith('Roadmap');
    expect(setSelectedOptions).toHaveBeenCalledWith(new Set(['project-new']), [
      { id: 'project-new', entity_type: 'INITIATIVE', name: 'Roadmap' },
    ]);
  });

  it('offers no creation for a name a listed project has', async () => {
    renderCreatingSelector(async () => undefined);
    expect(await screen.findByText('Launch plan')).toBeTruthy();

    fireEvent.input(screen.getByPlaceholderText('Change project...'), {
      target: { value: 'launch plan' },
    });

    await waitFor(() => expect(screen.queryByText('New project')).toBeNull());
    expect(screen.getByText('Launch plan')).toBeTruthy();
    expect(screen.queryByText(/Create project/)).toBeNull();
  });

  it('keeps the highlight on the create row as a page lands above it', async () => {
    const createNamed = vi.fn(async () => undefined);
    renderCreatingSelector(createNamed);
    const search = screen.getByPlaceholderText('Change project...');

    fireEvent.input(search, { target: { value: 'Road' } });
    expect(await screen.findByText('Create project “Road”')).toBeTruthy();
    fireEvent.keyDown(search, { key: 'ArrowDown' });
    sources.addProject?.('Roadmap 2027');
    expect(await screen.findByText('Roadmap 2027')).toBeTruthy();
    fireEvent.keyDown(search, { key: 'Enter' });

    await waitFor(() => expect(createNamed).toHaveBeenCalledWith('Road'));
  });

  it('keeps offering a typed name while the cache replays its answer', async () => {
    sources.refreshing = true;
    renderCreatingSelector(async () => undefined);

    fireEvent.input(screen.getByPlaceholderText('Change project...'), {
      target: { value: 'Roadmap' },
    });

    expect(await screen.findByText('Create project “Roadmap”')).toBeTruthy();
  });

  it('stays open with nothing selected when creating fails', async () => {
    const createNamed = vi.fn(async () => undefined);
    const { events, setSelectedOptions } = renderCreatingSelector(createNamed);

    fireEvent.input(screen.getByPlaceholderText('Change project...'), {
      target: { value: 'Roadmap' },
    });
    fireEvent.click(await screen.findByText('Create project “Roadmap”'));

    await waitFor(() => expect(createNamed).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(screen.queryByText('Creating…')).toBeNull());
    expect(screen.getByText('Create project “Roadmap”')).toBeTruthy();
    expect(setSelectedOptions).not.toHaveBeenCalled();
    expect(events).toEqual([]);
  });
});

describe('automated address suggestions in user selectors', () => {
  const people = [
    {
      id: 'macro|alice@example.com',
      name: 'Alice',
      email: 'alice@example.com',
    },
    {
      id: 'macro|noreply@example.com',
      name: 'No Reply',
      email: 'noreply@example.com',
    },
    {
      id: 'macro|notifications@example.com',
      name: 'Alerts',
      email: 'notifications@example.com',
    },
  ];

  it('hides automated contacts on empty browse and partial search when hideAutomatedAddresses is set, and reveals them on full address', async () => {
    sources.people.push(...people);
    render(() => (
      <PropertyEntitySelector
        config={{
          isMultiSelect: true,
          specificEntityType: 'USER',
          placeholder: 'Add guests',
          allowCustomEmail: true,
          hideAutomatedAddresses: true,
        }}
        selectedOptions={() => new Set()}
        setSelectedOptions={() => {}}
      />
    ));

    expect(sources.peopleModes).toEqual(['recipient']);
    expect(await screen.findByText('Alice')).toBeTruthy();
    expect(screen.queryByText('No Reply')).toBeNull();
    expect(screen.queryByText('Alerts')).toBeNull();

    const input = screen.getByPlaceholderText('Add guests');
    fireEvent.input(input, { target: { value: 'noreply' } });
    expect(screen.queryByText('No Reply')).toBeNull();

    fireEvent.input(input, { target: { value: 'noreply@example.com' } });
    expect(await screen.findByText('No Reply')).toBeTruthy();
    expect(screen.queryByText(/Add noreply@example\.com/)).toBeNull();

    fireEvent.input(input, { target: { value: 'macro|noreply@example.com' } });
    expect(await screen.findByText('No Reply')).toBeTruthy();
    expect(screen.queryByText(/Add macro\|/)).toBeNull();

    fireEvent.input(input, { target: { value: 'MACRO|noreply@example.com' } });
    expect(await screen.findByText('No Reply')).toBeTruthy();
    expect(screen.queryByText(/Add MACRO\|/i)).toBeNull();

    fireEvent.input(input, { target: { value: 'alice' } });
    expect(await screen.findByText('Alice')).toBeTruthy();
  });

  it('allows adding an unlisted automated address when typed in full and hides a selected automated guest once unchecked', async () => {
    sources.people.push(...people);
    const existing = {
      id: 'macro|noreply@example.com',
      name: 'No Reply',
      email: 'noreply@example.com',
    };
    const [selected, setSelected] = createSignal(new Set([existing.id]));
    render(() => (
      <PropertyEntitySelector
        config={{
          isMultiSelect: true,
          specificEntityType: 'USER',
          placeholder: 'Add guests',
          additionalUsers: () => [existing],
          allowCustomEmail: true,
          hideAutomatedAddresses: true,
        }}
        selectedOptions={selected}
        setSelectedOptions={setSelected}
      />
    ));

    expect(await screen.findByText('No Reply')).toBeTruthy();
    expect(screen.getByText('Alice')).toBeTruthy();
    expect(screen.queryByText('Alerts')).toBeNull();

    const input = screen.getByPlaceholderText('Add guests');
    fireEvent.input(input, { target: { value: 'noreply' } });
    expect(await screen.findByText('No Reply')).toBeTruthy();

    // Unchecking the existing automated guest drops it from suggestions.
    fireEvent.click(screen.getByText('No Reply'));
    expect(selected().has(existing.id)).toBe(false);
    expect(screen.queryByText('No Reply')).toBeNull();

    // Typing an unlisted automated address in full lets it be added cleanly.
    fireEvent.input(input, { target: { value: 'macro|bounce@example.com' } });
    const addRow = await screen.findByText(/bounce@example\.com/);
    expect(screen.queryByText(/macro\|bounce@example\.com/)).toBeNull();
    fireEvent.click(addRow);
    expect(selected().has('macro|bounce@example.com')).toBe(true);
  });

  it('keeps automated contacts listed in ordinary property pickers', async () => {
    sources.people.push(...people);
    render(() => (
      <PropertyEntitySelector
        config={{
          isMultiSelect: true,
          specificEntityType: 'USER',
          placeholder: 'Filter people',
        }}
        selectedOptions={() => new Set()}
        setSelectedOptions={() => {}}
      />
    ));

    expect(sources.peopleModes).toEqual(['property']);
    expect(await screen.findByText('Alice')).toBeTruthy();
    expect(screen.getByText('No Reply')).toBeTruthy();
    expect(screen.getByText('Alerts')).toBeTruthy();

    fireEvent.input(screen.getByPlaceholderText('Filter people'), {
      target: { value: 'noreply' },
    });
    expect(await screen.findByText('No Reply')).toBeTruthy();
  });

  it('preserves recipient-mode ranking order with an exact-name match ahead of a contains-only match', async () => {
    sources.people.push(
      { id: 'macro|jo@example.com', name: 'Jo', email: 'jo@example.com' },
      {
        id: 'macro|noreply-jo@example.com',
        name: 'Jo',
        email: 'noreply-jo@example.com',
      },
      {
        id: 'macro|banjo@example.com',
        name: 'Banjo',
        email: 'banjo@example.com',
      }
    );
    render(() => (
      <PropertyEntitySelector
        config={{
          isMultiSelect: true,
          specificEntityType: 'USER',
          placeholder: 'Add guests',
          allowCustomEmail: true,
          hideAutomatedAddresses: true,
        }}
        selectedOptions={() => new Set()}
        setSelectedOptions={() => {}}
      />
    ));

    fireEvent.input(screen.getByPlaceholderText('Add guests'), {
      target: { value: 'jo' },
    });
    const rows = await waitFor(() => {
      const elements = [
        ...document.querySelectorAll<HTMLElement>('[data-entity-index]'),
      ];
      expect(elements.length).toBeGreaterThanOrEqual(2);
      return elements;
    });
    const text = rows.map((row) => row.textContent ?? '');
    const joIndex = text.findIndex((value) => value.includes('jo@example.com'));
    const banjoIndex = text.findIndex((value) =>
      value.includes('banjo@example.com')
    );
    expect(joIndex).toBeGreaterThanOrEqual(0);
    expect(banjoIndex).toBeGreaterThan(joIndex);
    expect(text.some((value) => value.includes('noreply-jo@example.com'))).toBe(
      false
    );
  });
});
