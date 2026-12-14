import { ThrownResultError } from '@core/util/result';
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
import type { DatabaseViewColumn } from '../../database/core/database-view';
import { layOutVirtualLists } from '../components/virtual-list-layout';
import { AddPipelineRecordDialog } from './add-pipeline-record';
import { contactCreationError } from './contact-creation-error';

const crm = vi.hoisted(() => ({
  createCompany: vi.fn(async (_input: { name: string; domain?: string }) => ({
    id: 'new-company',
  })),
  createContact: vi.fn(),
  companies: vi.fn(() => ({
    companies: () => [
      { id: 'acme', name: 'Acme', domains: [{ domain: 'acme.com' }] },
    ],
    query: { isLoading: false },
  })),
  // The search service finds companies beyond the ones Quick Access keeps.
  companySearch: vi.fn((search: () => string) => ({
    companies: () =>
      search().trim()
        ? [
            {
              id: 'far',
              name: 'Far Corp',
              domains: [{ domain: 'far.example' }],
            },
          ]
        : [],
    isLoading: () => false,
    hasMore: () => false,
    isLoadingMore: () => false,
    loadMore: async () => {},
    error: () => undefined,
    retry: async () => {},
  })),
}));
const device = vi.hoisted(() => ({ touch: false }));
vi.mock('@core/mobile/isTouchDevice', () => ({
  isTouchDevice: () => device.touch,
}));
vi.mock('./use-crm', () => ({
  useCompanySearch: crm.companySearch,
  useCreateCompanyMutation: () => ({ mutateAsync: crm.createCompany }),
  useCreateContactMutation: () => ({ mutateAsync: crm.createContact }),
  useIsTeamAdmin: () => () => false,
  useQuickAccessCrmCompaniesQuery: crm.companies,
  useQuickAccessCrmContactsQuery: () => ({
    contacts: () => [],
    query: { isLoading: false },
  }),
}));

const columns: DatabaseViewColumn[] = [
  {
    id: 'company',
    name: 'Company',
    dataType: 'ENTITY',
    specificEntityType: 'COMPANY',
    isMultiSelect: false,
    options: [],
    writable: true,
  },
  {
    id: 'stage',
    name: 'Stage',
    dataType: 'SELECT_STRING',
    isMultiSelect: false,
    options: [
      { id: 'lead', label: 'Lead', color: null },
      { id: 'won', label: 'Won', color: null },
    ],
    writable: true,
  },
  {
    id: 'amount',
    name: 'Amount',
    dataType: 'NUMBER',
    isMultiSelect: false,
    options: [],
    writable: true,
  },
];

function setup(required = false, currentColumns = () => columns) {
  const onCreate = vi.fn(async () => true);
  const onClose = vi.fn();
  render(() => (
    <AddPipelineRecordDialog
      pipeline={{ name: 'Sales', recordType: 'company' }}
      columns={currentColumns()}
      initialValues={{ stage: 'Won' }}
      requirements={
        required
          ? [{ columnId: 'stage', optionId: 'won', fields: ['amount'] }]
          : []
      }
      onCreate={onCreate}
      onClose={onClose}
    />
  ));
  return { onCreate, onClose };
}

const scrolledIntoView = vi.fn<(this: Element) => void>(function (
  this: Element
) {});
beforeEach(() => {
  vi.spyOn(window, 'scrollTo').mockImplementation(() => {});
  Object.defineProperty(Element.prototype, 'scrollIntoView', {
    configurable: true,
    value: scrolledIntoView,
  });
});
afterEach(() => {
  Reflect.deleteProperty(Element.prototype, 'scrollIntoView');
  device.touch = false;
  cleanup();
  vi.clearAllMocks();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe('AddPipelineRecordDialog', () => {
  it('follows a renamed stage identity and refuses a deleted selected stage', async () => {
    const [current, setCurrent] = createSignal(columns);
    const { onCreate } = setup(true, current);
    await userEvent.type(
      screen.getByRole('combobox', { name: 'Find or add a company' }),
      'acme'
    );
    await userEvent.click(await screen.findByRole('option', { name: /Acme/ }));
    setCurrent((before) =>
      before.map((column) =>
        column.id === 'stage'
          ? {
              ...column,
              options: column.options.map((option) =>
                option.id === 'won'
                  ? { ...option, label: 'Negotiation' }
                  : option
              ),
            }
          : column
      )
    );
    expect(
      screen.getByRole('button', { name: /Stage:/ }).textContent
    ).toContain('Negotiation');
    fireEvent.click(screen.getByRole('button', { name: /^Add deal/ }));
    expect(screen.getByRole('alert').textContent).toContain('Amount');
    await userEvent.click(screen.getByRole('button', { name: /Amount/ }));
    fireEvent.input(screen.getByRole('textbox', { name: 'Edit Amount' }), {
      target: { value: '100' },
    });
    fireEvent.keyDown(screen.getByRole('textbox', { name: 'Edit Amount' }), {
      key: 'Enter',
    });
    setCurrent((before) =>
      before.map((column) =>
        column.id === 'stage' ? { ...column, options: [] } : column
      )
    );
    fireEvent.click(screen.getByRole('button', { name: /^Add deal/ }));
    expect(screen.getByRole('alert').textContent).toContain(
      'Stage option was deleted'
    );
    expect(onCreate).not.toHaveBeenCalled();
    expect(
      screen.getByRole('button', { name: /Amount/ }).textContent
    ).toContain('100');
    // Deleting the entire field removes its stale value but keeps other edits.
    setCurrent((before) => before.filter((column) => column.id !== 'stage'));
    expect(screen.queryByRole('alert')).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: /^Add deal/ }));
    await waitFor(() =>
      expect(onCreate).toHaveBeenCalledWith(
        expect.objectContaining({ values: { company: 'acme', amount: 100 } })
      )
    );
  });

  it('preserves the draft after missing stage fields and submits after they are filled', async () => {
    const { onCreate, onClose } = setup(true);
    await userEvent.type(
      screen.getByRole('combobox', { name: 'Find or add a company' }),
      'acme'
    );
    await userEvent.click(await screen.findByRole('option', { name: /Acme/ }));
    fireEvent.click(screen.getByRole('button', { name: /^Add deal/ }));
    expect(screen.getByRole('alert').textContent).toContain('Amount');
    expect(onCreate).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();
    expect(screen.getByText('acme.com')).toBeTruthy();
    // The Amount field is described by the message above the buttons, and
    // comes into view with focus.
    const amountField = screen.getByRole('group', { name: /Amount/ });
    expect(
      document.getElementById(
        amountField.getAttribute('aria-describedby') ?? ''
      )
    ).toBe(screen.getByRole('alert'));
    await waitFor(() =>
      expect(document.activeElement).toBe(
        screen.getByRole('button', { name: /Amount/ })
      )
    );
    expect(scrolledIntoView.mock.contexts).toContain(amountField);
    await userEvent.click(screen.getByRole('button', { name: /Amount/ }));
    const input = screen.getByRole('textbox', { name: 'Edit Amount' });
    fireEvent.input(input, { target: { value: '0' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    fireEvent.click(screen.getByRole('button', { name: /^Add deal/ }));
    await waitFor(() =>
      expect(onCreate).toHaveBeenCalledExactlyOnceWith(
        expect.objectContaining({
          values: { company: 'acme', stage: 'Won', amount: 0 },
        })
      )
    );
  });

  it('waits for a company, then creates one row with the lane stage and every field', async () => {
    const { onCreate, onClose } = setup();
    const submit = screen.getByRole('button', { name: /^Add deal/ });
    expect(submit).toHaveProperty('disabled', true);
    expect(screen.getByRole('button', { name: /Stage: Won/ })).toBeTruthy();

    await userEvent.type(
      screen.getByRole('combobox', { name: 'Find or add a company' }),
      'acm'
    );
    await userEvent.click(await screen.findByRole('option', { name: /Acme/ }));
    expect(screen.getByText('acme.com')).toBeTruthy();

    await userEvent.click(screen.getByRole('button', { name: /Amount/ }));
    const amount = screen.getByRole('textbox', { name: 'Edit Amount' });
    fireEvent.input(amount, { target: { value: '5000' } });
    fireEvent.keyDown(amount, { key: 'Enter' });

    expect(submit).toHaveProperty('disabled', false);
    fireEvent.click(submit);
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
    expect(onCreate).toHaveBeenCalledExactlyOnceWith({
      values: { company: 'acme', stage: 'Won', amount: 5000 },
      open: false,
      intentId: expect.stringMatching(/^pipeline-record:/),
      option: undefined,
    });
  });

  it('loads the company list for the pipeline page and offers it', async () => {
    setup();
    expect(crm.companies).toHaveBeenCalledOnce();
    await userEvent.type(
      screen.getByRole('combobox', { name: 'Find or add a company' }),
      'acme'
    );
    expect(await screen.findByRole('option', { name: /Acme/ })).toBeTruthy();
  });

  it('reads no company list when the row is added from the company page', async () => {
    const onCreate = vi.fn(async () => true);
    const onClose = vi.fn();
    render(() => (
      <AddPipelineRecordDialog
        pipeline={{ name: 'Sales', recordType: 'company' }}
        columns={columns}
        initialValues={{ stage: 'Lead' }}
        record={{ id: 'acme', name: 'Acme', detail: 'acme.com' }}
        onCreate={onCreate}
        onClose={onClose}
      />
    ));
    expect(crm.companies).not.toHaveBeenCalled();
    expect(
      screen.queryByRole('combobox', { name: 'Find or add a company' })
    ).toBeNull();
    expect(screen.getByText('Acme')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: /^Add deal/ }));
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
    expect(onCreate).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({
        values: { company: 'acme', stage: 'Lead' },
      })
    );
  });

  it('reads no company list when the row is added from the contact page', () => {
    render(() => (
      <AddPipelineRecordDialog
        pipeline={{ name: 'Hiring', recordType: 'contact' }}
        columns={columns}
        initialValues={{}}
        record={{ id: 'maya', name: 'Maya Ortiz', detail: 'maya@example.com' }}
        onCreate={vi.fn(async () => true)}
        onClose={vi.fn()}
      />
    ));
    expect(crm.companies).not.toHaveBeenCalled();
    expect(crm.companySearch).not.toHaveBeenCalled();
    expect(screen.getByText('Maya Ortiz')).toBeTruthy();
  });

  it('adds a new contact to a company only the server search found', async () => {
    layOutVirtualLists();
    crm.createContact.mockResolvedValueOnce({ id: 'jane' });
    const onCreate = vi.fn(async () => true);
    const onClose = vi.fn();
    render(() => (
      <AddPipelineRecordDialog
        pipeline={{ name: 'Hiring', recordType: 'contact' }}
        columns={[
          {
            id: 'person',
            name: 'Person',
            dataType: 'ENTITY',
            specificEntityType: 'CONTACT',
            isMultiSelect: false,
            options: [],
            writable: true,
          },
        ]}
        initialValues={{}}
        onCreate={onCreate}
        onClose={onClose}
      />
    ));
    await userEvent.type(
      screen.getByRole('combobox', { name: 'Find or add a contact' }),
      'Jane Roe'
    );
    await userEvent.click(
      await screen.findByRole('option', { name: 'Add contact “Jane Roe”' })
    );
    await userEvent.type(
      screen.getByRole('textbox', { name: 'Email' }),
      'jane@far.example'
    );
    await userEvent.click(
      screen.getByRole('button', { name: 'Choose a company' })
    );
    await userEvent.type(
      await screen.findByPlaceholderText('Search companies…'),
      'far'
    );
    await userEvent.click(
      await screen.findByRole('option', { name: /Far Corp/ })
    );
    expect(
      screen.getByRole('button', { name: 'Company: Far Corp' })
    ).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: /^Add contact/ }));
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
    expect(crm.createContact).toHaveBeenCalledExactlyOnceWith({
      companyId: 'far',
      name: 'Jane Roe',
      email: 'jane@far.example',
    });
    expect(onCreate).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({ values: { person: 'jane' } })
    );
  });

  it('marks a new contact without a company on its company field and takes focus there', async () => {
    render(() => (
      <AddPipelineRecordDialog
        pipeline={{ name: 'Hiring', recordType: 'contact' }}
        columns={[
          {
            id: 'person',
            name: 'Person',
            dataType: 'ENTITY',
            specificEntityType: 'CONTACT',
            isMultiSelect: false,
            options: [],
            writable: true,
          },
          columns[1],
          columns[2],
        ]}
        initialValues={{}}
        onCreate={vi.fn(async () => true)}
        onClose={vi.fn()}
      />
    ));
    await userEvent.type(
      screen.getByRole('combobox', { name: 'Find or add a contact' }),
      'Jane Roe{Enter}'
    );
    await userEvent.type(
      screen.getByRole('textbox', { name: 'Email' }),
      'jane@nowhere.example'
    );
    fireEvent.click(screen.getByRole('button', { name: /^Add contact/ }));

    const company = screen.getByRole('button', { name: 'Choose a company' });
    await waitFor(() => expect(document.activeElement).toBe(company));
    expect(company.getAttribute('aria-invalid')).toBe('true');
    const message = document.getElementById(
      company.getAttribute('aria-describedby') ?? ''
    );
    expect(message).toBe(screen.getByRole('alert'));
    const personField = screen.getByRole('group', { name: /Person/ });
    expect(personField.contains(message)).toBe(true);
    expect(scrolledIntoView.mock.contexts).toContain(personField);
    expect(
      screen
        .getByRole('textbox', { name: 'Email' })
        .getAttribute('aria-invalid')
    ).toBeNull();
    expect(crm.createContact).not.toHaveBeenCalled();

    await userEvent.click(screen.getByRole('button', { name: /Amount/ }));
    const amount = screen.getByRole('textbox', { name: 'Edit Amount' });
    fireEvent.input(amount, { target: { value: '100' } });
    fireEvent.keyDown(amount, { key: 'Enter' });
    expect(company.getAttribute('aria-invalid')).toBe('true');
  });

  it('marks a new contact’s refused email on the email field', async () => {
    render(() => (
      <AddPipelineRecordDialog
        pipeline={{ name: 'Hiring', recordType: 'contact' }}
        columns={[
          {
            id: 'person',
            name: 'Person',
            dataType: 'ENTITY',
            specificEntityType: 'CONTACT',
            isMultiSelect: false,
            options: [],
            writable: true,
          },
        ]}
        initialValues={{}}
        onCreate={vi.fn(async () => true)}
        onClose={vi.fn()}
      />
    ));
    await userEvent.type(
      screen.getByRole('combobox', { name: 'Find or add a contact' }),
      'Jane Roe{Enter}'
    );
    await userEvent.type(
      screen.getByRole('textbox', { name: 'Email' }),
      'jane'
    );
    await userEvent.click(screen.getByRole('button', { name: /^Add contact/ }));

    const email = screen.getByRole('textbox', { name: 'Email' });
    await waitFor(() => expect(document.activeElement).toBe(email));
    expect(email.getAttribute('aria-invalid')).toBe('true');
    expect(
      document.getElementById(email.getAttribute('aria-describedby') ?? '')
    ).toBe(screen.getByRole('alert'));
    expect(
      screen
        .getByRole('button', { name: 'Choose a company' })
        .getAttribute('aria-invalid')
    ).toBeNull();
  });

  it('keeps a new company’s refusal when its domain tidies itself as focus leaves it', async () => {
    vi.spyOn(document, 'hasFocus').mockReturnValue(true);
    setup();
    await userEvent.type(
      screen.getByRole('combobox', { name: 'Find or add a company' }),
      'Initech{Enter}'
    );
    fireEvent.input(screen.getByRole('textbox', { name: 'Company name' }), {
      target: { value: '' },
    });
    await userEvent.type(
      screen.getByRole('textbox', { name: 'Domain' }),
      'www.initech.com{Enter}'
    );

    const name = screen.getByRole('textbox', { name: 'Company name' });
    await waitFor(() => expect(document.activeElement).toBe(name));
    expect(screen.getByRole('textbox', { name: 'Domain' })).toHaveProperty(
      'value',
      'initech.com'
    );
    expect(name.getAttribute('aria-invalid')).toBe('true');
    expect(
      document.getElementById(name.getAttribute('aria-describedby') ?? '')
    ).toBe(screen.getByRole('alert'));
  });

  it('keeps the other missing stage fields marked when one is filled', async () => {
    render(() => (
      <AddPipelineRecordDialog
        pipeline={{ name: 'Sales', recordType: 'company' }}
        columns={[
          ...columns,
          {
            id: 'probability',
            name: 'Probability',
            dataType: 'NUMBER',
            isMultiSelect: false,
            options: [],
            writable: true,
          },
        ]}
        initialValues={{ stage: 'Won' }}
        requirements={[
          {
            columnId: 'stage',
            optionId: 'won',
            fields: ['amount', 'probability'],
          },
        ]}
        onCreate={vi.fn(async () => true)}
        onClose={vi.fn()}
      />
    ));
    await userEvent.type(
      screen.getByRole('combobox', { name: 'Find or add a company' }),
      'acme'
    );
    await userEvent.click(await screen.findByRole('option', { name: /Acme/ }));
    fireEvent.click(screen.getByRole('button', { name: /^Add deal/ }));
    const described = (name: RegExp) =>
      screen.getByRole('group', { name }).getAttribute('aria-describedby');
    expect(described(/Amount/)).not.toBeNull();
    expect(described(/Probability/)).not.toBeNull();

    await userEvent.click(screen.getByRole('button', { name: /Amount/ }));
    const amount = screen.getByRole('textbox', { name: 'Edit Amount' });
    fireEvent.input(amount, { target: { value: '100' } });
    fireEvent.keyDown(amount, { key: 'Enter' });
    expect(described(/Amount/)).toBeNull();
    expect(document.getElementById(described(/Probability/) ?? '')).toBe(
      screen.getByRole('alert')
    );
  });

  it('keeps a field still being edited when the form submits', async () => {
    const { onCreate } = setup();
    await userEvent.type(
      screen.getByRole('combobox', { name: 'Find or add a company' }),
      'acme'
    );
    await userEvent.click(await screen.findByRole('option', { name: /Acme/ }));
    await userEvent.click(screen.getByRole('button', { name: /Amount/ }));
    await userEvent.type(
      screen.getByRole('textbox', { name: 'Edit Amount' }),
      '750'
    );
    fireEvent.submit(screen.getByRole('form', { name: /^Add deal/ }));
    await waitFor(() =>
      expect(onCreate).toHaveBeenCalledExactlyOnceWith(
        expect.objectContaining({
          values: { company: 'acme', stage: 'Won', amount: 750 },
        })
      )
    );
  });

  it('creates a new select option with the row', async () => {
    const { onCreate } = setup();
    await userEvent.type(
      screen.getByRole('combobox', { name: 'Find or add a company' }),
      'acme'
    );
    await userEvent.click(await screen.findByRole('option', { name: /Acme/ }));
    await userEvent.click(screen.getByRole('button', { name: /Stage: Won/ }));
    await userEvent.type(
      await screen.findByRole('combobox', { name: 'Search Stage options' }),
      'Negotiation'
    );
    await userEvent.click(await screen.findByText('Create “Negotiation”'));
    expect(
      screen.getByRole('button', { name: /Stage: Negotiation/ })
    ).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: /^Add deal/ }));
    await waitFor(() =>
      expect(onCreate).toHaveBeenCalledExactlyOnceWith(
        expect.objectContaining({
          values: { company: 'acme', stage: 'Negotiation' },
          option: 'Negotiation',
        })
      )
    );
  });

  it('creates a company searched by domain before its row, and keeps it on a retry', async () => {
    const { onCreate, onClose } = setup();
    onCreate.mockResolvedValueOnce(false);
    await userEvent.type(
      screen.getByRole('combobox', { name: 'Find or add a company' }),
      'globex.com'
    );
    await userEvent.click(
      await screen.findByRole('option', { name: 'Add company “globex.com”' })
    );
    expect(
      screen.getByRole('textbox', { name: 'Company name' })
    ).toHaveProperty('value', 'Globex');
    expect(screen.getByRole('textbox', { name: 'Domain' })).toHaveProperty(
      'value',
      'globex.com'
    );

    fireEvent.click(screen.getByRole('button', { name: /^Add deal/ }));
    expect((await screen.findByRole('alert')).textContent).toBe(
      'Could not add this deal. Try again.'
    );
    expect(onClose).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole('button', { name: /^Add deal/ }));
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
    expect(crm.createCompany).toHaveBeenCalledExactlyOnceWith({
      name: 'Globex',
      domain: 'globex.com',
    });
    const [first, second] = onCreate.mock.calls as unknown as [
      { values: object; intentId: string },
      { values: object; intentId: string },
    ][];
    expect(first[0].values).toEqual({ company: 'new-company', stage: 'Won' });
    expect(second[0]).toEqual(first[0]);
  });

  it('adds the company typed with Enter when it is the only row', async () => {
    setup();
    await userEvent.type(
      screen.getByRole('combobox', { name: 'Find or add a company' }),
      'Initech{Enter}'
    );
    expect(
      screen.getByRole('textbox', { name: 'Company name' })
    ).toHaveProperty('value', 'Initech');
  });

  it('moves keyboard focus on to the next field when a company is chosen', async () => {
    setup();
    await userEvent.type(
      screen.getByRole('combobox', { name: 'Find or add a company' }),
      'acm{Enter}'
    );
    await waitFor(() =>
      expect(document.activeElement).toBe(
        screen.getByRole('button', { name: /Stage: Won/ })
      )
    );

    await userEvent.tab({ shift: true });
    expect(document.activeElement).toBe(
      screen.getByRole('button', { name: 'Change company' })
    );
    await userEvent.keyboard('{Enter}');
    await waitFor(() =>
      expect(document.activeElement).toBe(
        screen.getByRole('combobox', { name: 'Find or add a company' })
      )
    );
  });

  it('focuses a checkbox when it is the next field', async () => {
    setup(false, () => [
      columns[0],
      {
        id: 'hot',
        name: 'Hot',
        dataType: 'BOOLEAN',
        isMultiSelect: false,
        options: [],
        writable: true,
      },
      columns[1],
    ]);
    await userEvent.type(
      screen.getByRole('combobox', { name: 'Find or add a company' }),
      'acm{Enter}'
    );
    await waitFor(() =>
      expect(document.activeElement).toBe(screen.getByRole('checkbox'))
    );
  });

  it('returns focus to the search from a new company', async () => {
    setup();
    await userEvent.type(
      screen.getByRole('combobox', { name: 'Find or add a company' }),
      'Initech{Enter}'
    );
    await userEvent.click(
      screen.getByRole('button', { name: 'Choose an existing company' })
    );
    await waitFor(() =>
      expect(document.activeElement).toBe(
        screen.getByRole('combobox', { name: 'Find or add a company' })
      )
    );
  });

  it('leaves focus alone on a phone when a company is chosen', async () => {
    device.touch = true;
    setup();
    await userEvent.type(
      screen.getByRole('combobox', { name: 'Find or add a company' }),
      'acm{Enter}'
    );
    expect(screen.getByRole('button', { name: 'Change company' })).toBeTruthy();
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(document.activeElement).toBe(document.body);
  });

  it('focuses Add deal for another try when a new company’s row is refused', async () => {
    const { onCreate } = setup();
    onCreate.mockResolvedValueOnce(false);
    await userEvent.type(
      screen.getByRole('combobox', { name: 'Find or add a company' }),
      'Initech{Enter}'
    );
    await userEvent.type(
      screen.getByRole('textbox', { name: 'Company name' }),
      '{Enter}'
    );
    expect(
      await screen.findByText('Could not add this deal. Try again.')
    ).toBeTruthy();
    await waitFor(() =>
      expect(document.activeElement).toBe(
        screen.getByRole('button', { name: /^Add deal/ })
      )
    );
  });

  it('takes no space typed into a new company’s domain', async () => {
    setup();
    await userEvent.type(
      screen.getByRole('combobox', { name: 'Find or add a company' }),
      'Initech'
    );
    await userEvent.click(
      await screen.findByRole('option', { name: 'Add company “Initech”' })
    );
    await userEvent.type(
      screen.getByRole('textbox', { name: 'Domain' }),
      'init ech.com'
    );
    expect(screen.getByRole('textbox', { name: 'Domain' })).toHaveProperty(
      'value',
      'initech.com'
    );
  });

  it('explains a new company it cannot save instead of submitting it', async () => {
    const { onCreate } = setup();
    await userEvent.type(
      screen.getByRole('combobox', { name: 'Find or add a company' }),
      'Initech'
    );
    await userEvent.click(
      await screen.findByRole('option', { name: 'Add company “Initech”' })
    );
    fireEvent.input(screen.getByRole('textbox', { name: 'Domain' }), {
      target: { value: 'https://invalid' },
    });
    fireEvent.click(screen.getByRole('button', { name: /^Add deal/ }));
    expect(screen.getByRole('alert').textContent).toBe(
      'Enter a valid domain like acme.com'
    );
    expect(crm.createCompany).not.toHaveBeenCalled();
    expect(onCreate).not.toHaveBeenCalled();
  });
});

it('starts a deal Open in USD and submits an explicitly chosen outcome and currency', async () => {
  const onCreate = vi.fn(async () => true);
  const onClose = vi.fn();
  const commercial: DatabaseViewColumn[] = [
    ...columns,
    {
      id: 'outcome',
      name: 'Outcome',
      dataType: 'SELECT_STRING',
      isMultiSelect: false,
      writable: true,
      fixedOptions: true,
      defaultValue: 'Open',
      options: [
        { id: 'open', label: 'Open', color: null },
        { id: 'lost', label: 'Lost', color: null },
      ],
    },
    {
      id: 'currency',
      name: 'Amount currency',
      dataType: 'SELECT_STRING',
      isMultiSelect: false,
      writable: true,
      fixedOptions: true,
      defaultValue: 'USD',
      options: [
        { id: 'usd', label: 'USD', color: null },
        { id: 'eur', label: 'EUR', color: null },
      ],
    },
  ];
  render(() => (
    <AddPipelineRecordDialog
      pipeline={{ name: 'Sales', recordType: 'company' }}
      columns={commercial}
      initialValues={{ amount: 50 }}
      onCreate={onCreate}
      onClose={onClose}
    />
  ));
  await userEvent.type(
    screen.getByRole('combobox', { name: 'Find or add a company' }),
    'acme'
  );
  await userEvent.click(await screen.findByRole('option', { name: /Acme/ }));
  await userEvent.click(screen.getByRole('button', { name: /Outcome: Open/ }));
  await userEvent.click(await screen.findByRole('option', { name: 'Lost' }));
  await userEvent.click(
    screen.getByRole('button', { name: /Amount currency: USD/ })
  );
  await userEvent.click(await screen.findByRole('option', { name: 'EUR' }));
  await userEvent.click(screen.getByRole('button', { name: /^Add deal/ }));
  await waitFor(() =>
    expect(onCreate).toHaveBeenCalledWith(
      expect.objectContaining({
        values: {
          company: 'acme',
          amount: 50,
          outcome: 'Lost',
          currency: 'EUR',
        },
      })
    )
  );
});

it('moves keyboard focus on to the next field when a new contact takes the suggested company', async () => {
  crm.companies.mockReturnValueOnce({
    companies: () => [
      { id: 'acme', name: 'Acme', domains: [{ domain: 'acme.example.com' }] },
    ],
    query: { isLoading: false },
  });
  render(() => (
    <AddPipelineRecordDialog
      pipeline={{ name: 'Hiring', recordType: 'contact' }}
      columns={[
        {
          id: 'person',
          name: 'Person',
          dataType: 'ENTITY',
          specificEntityType: 'CONTACT',
          isMultiSelect: false,
          options: [],
          writable: true,
        },
        columns[1],
      ]}
      initialValues={{}}
      onCreate={vi.fn(async () => true)}
      onClose={vi.fn()}
    />
  ));
  await userEvent.type(
    screen.getByRole('combobox', { name: 'Find or add a contact' }),
    'Jane Roe{Enter}'
  );
  await userEvent.type(
    screen.getByRole('textbox', { name: 'Email' }),
    'jane@acme.example.com'
  );
  await userEvent.click(
    screen.getByRole('button', { name: /Use suggested company: Acme/ })
  );
  expect(screen.getByRole('button', { name: 'Company: Acme' })).toBeTruthy();
  await waitFor(() =>
    expect(document.activeElement).toBe(
      screen.getByRole('button', { name: /Stage/ })
    )
  );
});

it("tells only an admin to restore a person's archived company", () => {
  const archived = new ThrownResultError([
    { code: 'COMPANY_ARCHIVED', message: 'refused' },
  ]);
  expect(contactCreationError(archived, true)).toMatch(/restore it first/i);
  expect(contactCreationError(archived, false)).not.toMatch(/restore/i);
});
