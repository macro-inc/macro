import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  type CompanyOption,
  type CompanySearch,
  CompanySelect,
} from './company-select';
import { layOutVirtualLists } from './virtual-list-layout';

const LISTED: CompanyOption[] = [
  { id: 'delta', name: 'Delta Corp d4', domain: 'delta.example' },
  { id: 'deltaforce', name: 'Deltaforce', domain: 'deltaforce.example' },
  { id: 'globex', name: 'Globex', domain: 'globex.example' },
];
const FAR: CompanyOption = {
  id: 'far',
  name: 'Delta Far',
  domain: 'far.example',
};

function serverSearch() {
  const [companies, setCompanies] = createSignal<readonly CompanyOption[]>([]);
  const [loading, setLoading] = createSignal(false);
  const [failed, setFailed] = createSignal(false);
  const searches: string[] = [];
  const search: CompanySearch = {
    onSearch: (text) => searches.push(text),
    companies,
    loading,
    failed,
    retry: vi.fn(),
  };
  return { search, searches, setCompanies, setLoading, setFailed };
}

function mount(search?: CompanySearch) {
  const onChange = vi.fn();
  const [value, setValue] = createSignal<CompanyOption>();
  render(() => (
    <CompanySelect
      companies={LISTED}
      search={search}
      value={value()}
      onChange={(company) => {
        setValue(company);
        onChange(company);
      }}
      loading={false}
    />
  ));
  return onChange;
}

async function typeSearch(text: string) {
  await userEvent.click(
    screen.getByRole('button', { name: 'Choose a company' })
  );
  const field = await screen.findByPlaceholderText('Search companies…');
  await userEvent.type(field, text);
  return field;
}

const listed = () =>
  screen.queryAllByRole('option').map((option) => option.textContent);
const highlighted = () =>
  screen
    .queryAllByRole('option')
    .find((option) => option.hasAttribute('data-highlighted'))?.textContent;
/** The text of the rendered option the search box names as active. */
const activeOption = (field: HTMLElement) => {
  const id = field.getAttribute('aria-activedescendant');
  const option = id ? document.getElementById(id) : null;
  return option?.getAttribute('role') === 'option'
    ? option.textContent
    : undefined;
};

beforeEach(layOutVirtualLists);
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe('CompanySelect search', () => {
  it('finds a company by the words of its name typed in any order', async () => {
    mount();
    await typeSearch('d4 Delta');
    expect(listed()).toEqual(['Delta Corp d4delta.example']);
  });

  it('matches a typed word against the domain too', async () => {
    mount();
    await typeSearch('delta.example corp');
    expect(listed()).toEqual(['Delta Corp d4delta.example']);
  });

  it("lists the server's matches after the listed ones, each company once", async () => {
    const server = serverSearch();
    mount(server.search);
    await typeSearch('delta');
    server.setCompanies([LISTED[0], FAR]);
    await waitFor(() =>
      expect(listed()).toEqual([
        'Delta Corp d4delta.example',
        'Deltaforcedeltaforce.example',
        'Delta Farfar.example',
      ])
    );
    expect(server.searches.at(-1)).toBe('delta');
  });

  it("keeps the keyboard's row and order while the server's matches arrive", async () => {
    const server = serverSearch();
    mount(server.search);
    const field = await typeSearch('delta');
    await userEvent.keyboard('{ArrowDown}');
    const reached = highlighted();
    expect(reached).toBeDefined();

    server.setCompanies([FAR]);
    await waitFor(() =>
      expect(listed()).toEqual([
        'Delta Corp d4delta.example',
        'Deltaforcedeltaforce.example',
        'Delta Farfar.example',
      ])
    );
    expect(highlighted()).toBe(reached);
    expect(field).toBe(document.activeElement);
  });

  it("names the highlighted row as the search's active option after the server's matches arrive", async () => {
    const server = serverSearch();
    mount(server.search);
    const field = await typeSearch('delta');
    await waitFor(() =>
      expect(highlighted()).toBe('Delta Corp d4delta.example')
    );
    server.setCompanies([FAR]);
    await waitFor(() => expect(listed()).toHaveLength(3));
    await waitFor(() => expect(activeOption(field)).toBe(highlighted()));
    expect(activeOption(field)).toBe('Delta Corp d4delta.example');
  });

  it('keeps the highlighted row in the page while the list scrolls away from it', async () => {
    const many = Array.from({ length: 40 }, (_, index) => ({
      id: `acme-${index}`,
      name: `Acme ${index}`,
    }));
    render(() => (
      <CompanySelect
        companies={many}
        value={undefined}
        onChange={vi.fn()}
        loading={false}
      />
    ));
    const field = await typeSearch('acme');
    await waitFor(() => expect(highlighted()).toBe('Acme 0'));

    const listbox = screen.getByRole('listbox');
    listbox.scrollTop = 32 * 30;
    fireEvent.scroll(listbox);
    await waitFor(() => expect(listed()).toContain('Acme 30'));
    expect(highlighted()).toBe('Acme 0');
    expect(activeOption(field)).toBe('Acme 0');
  });

  it('lists a server match the listed words would miss, as the server found it', async () => {
    const server = serverSearch();
    mount(server.search);
    await typeSearch('cafe');
    expect(listed()).toEqual([]);
    server.setCompanies([{ id: 'cafe', name: 'Café Delta' }]);
    await waitFor(() => expect(listed()).toEqual(['Café Delta']));
  });

  it('picks a company only the server found', async () => {
    const server = serverSearch();
    const onChange = mount(server.search);
    await typeSearch('far');
    server.setCompanies([FAR]);
    await userEvent.click(
      await screen.findByRole('option', { name: /Delta Far/ })
    );
    expect(onChange).toHaveBeenCalledExactlyOnceWith(FAR);
    expect(server.searches.at(-1)).toBe('');

    // Reopened with an empty search, the chooser still lists the choice.
    await userEvent.click(
      screen.getByRole('button', { name: 'Company: Delta Far' })
    );
    const chosen = await screen.findByRole('option', { name: /Delta Far/ });
    expect(chosen.getAttribute('aria-selected')).toBe('true');
  });

  it('offers Retry when the server search fails, instead of no matches', async () => {
    const server = serverSearch();
    server.setFailed(true);
    mount(server.search);
    await typeSearch('initech');
    expect(screen.getByRole('alert')).toBeTruthy();
    await userEvent.click(screen.getByRole('button', { name: 'Retry' }));
    expect(server.search.retry).toHaveBeenCalledOnce();
  });

  it("waits for the server's matches before saying none match", async () => {
    const server = serverSearch();
    server.setLoading(true);
    mount(server.search);
    await typeSearch('initech');
    expect(screen.queryByRole('listbox')).toBeNull();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(screen.getByLabelText('Loading companies')).toBeTruthy();
  });
});

describe('CompanySelect keyboard', () => {
  it('leaves Control+Enter to the form', async () => {
    const onFormKey = vi.fn();
    render(() => (
      <div onKeyDown={(event) => onFormKey(event.key, event.ctrlKey)}>
        <CompanySelect
          companies={LISTED}
          value={undefined}
          onChange={vi.fn()}
          loading={false}
        />
      </div>
    ));
    await userEvent.tab();
    await userEvent.keyboard('{Control>}{Enter}{/Control}');
    expect(onFormKey).toHaveBeenCalledWith('Enter', true);
    expect(screen.queryByPlaceholderText('Search companies…')).toBeNull();
  });

  it('is reached with Tab and opens on Enter with its search focused', async () => {
    const onChange = mount();
    await userEvent.tab();
    const trigger = screen.getByRole('button', { name: 'Choose a company' });
    expect(document.activeElement).toBe(trigger);

    await userEvent.keyboard('{Enter}');
    const field = await screen.findByPlaceholderText('Search companies…');
    await waitFor(() => expect(document.activeElement).toBe(field));

    await userEvent.keyboard('glob{ArrowDown}{Enter}');
    expect(onChange).toHaveBeenCalledExactlyOnceWith(LISTED[2]);
  });

  it('highlights the first match as you type, so Enter picks a lone match', async () => {
    const onChange = mount();
    await typeSearch('glob');
    await waitFor(() => expect(highlighted()).toBe('Globexglobex.example'));
    await userEvent.keyboard('{Enter}');
    expect(onChange).toHaveBeenCalledExactlyOnceWith(LISTED[2]);
  });

  it('closes when Enter picks the company already chosen', async () => {
    const onChange = mount();
    await typeSearch('glob');
    await userEvent.keyboard('{Enter}');
    await userEvent.click(
      screen.getByRole('button', { name: 'Company: Globex' })
    );
    const field = await screen.findByPlaceholderText('Search companies…');
    await userEvent.type(field, 'glob');
    await waitFor(() => expect(highlighted()).toBe('Globexglobex.example'));
    await userEvent.keyboard('{Enter}');
    expect(onChange).toHaveBeenNthCalledWith(2, LISTED[2]);
    const trigger = screen.getByRole('button', { name: 'Company: Globex' });
    await waitFor(() =>
      expect(trigger.getAttribute('aria-expanded')).toBe('false')
    );
  });

  it('opens with an empty search after Enter picks the company already chosen', async () => {
    const server = serverSearch();
    mount(server.search);
    await typeSearch('glob');
    await userEvent.keyboard('{Enter}');
    const trigger = screen.getByRole('button', { name: 'Company: Globex' });
    await userEvent.click(trigger);
    await userEvent.type(
      await screen.findByPlaceholderText('Search companies…'),
      'glob'
    );
    await waitFor(() => expect(highlighted()).toBe('Globexglobex.example'));
    await userEvent.keyboard('{Enter}');
    await waitFor(() =>
      expect(trigger.getAttribute('aria-expanded')).toBe('false')
    );
    expect(server.searches.at(-1)).toBe('');

    await userEvent.click(trigger);
    const field = await screen.findByPlaceholderText('Search companies…');
    expect((field as HTMLInputElement).value).toBe('');
    expect(listed()).toEqual([
      'Delta Corp d4delta.example',
      'Deltaforcedeltaforce.example',
      'Globexglobex.example',
    ]);
  });

  it('moves the arrows on from the first match', async () => {
    const onChange = mount();
    await typeSearch('delta');
    await waitFor(() =>
      expect(highlighted()).toBe('Delta Corp d4delta.example')
    );
    await userEvent.keyboard('{ArrowDown}{Enter}');
    expect(onChange).toHaveBeenCalledExactlyOnceWith(LISTED[1]);
  });

  it('leaves the Enter that confirms an input method’s text to the input', async () => {
    const onChange = mount();
    const field = await typeSearch('glob');
    await waitFor(() => expect(highlighted()).toBe('Globexglobex.example'));
    fireEvent.keyDown(field, { key: 'Enter', isComposing: true });
    expect(onChange).not.toHaveBeenCalled();
  });

  it.each([
    ['Space', ' '],
    ['ArrowDown', '{ArrowDown}'],
    ['ArrowUp', '{ArrowUp}'],
  ])('opens on %s too', async (_name, key) => {
    mount();
    await userEvent.tab();
    await userEvent.keyboard(key);
    const field = await screen.findByPlaceholderText('Search companies…');
    await waitFor(() => expect(document.activeElement).toBe(field));
  });
});
