import {
  type CombinedRecipientItem,
  recipientEntityMapper,
  type WithCustomUserInput,
} from '@core/user';
import type { RecipientSource } from '@core/user/recipient-source';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { createSignal, type JSX } from 'solid-js';
import { createStore } from 'solid-js/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { RecipientSelector } from './RecipientSelector';

vi.mock('@core/context/user', () => ({
  useEmail: () => () => 'me@example.com',
  useUserId: () => () => 'macro|me@example.com',
}));
vi.mock('@core/user/dmActivity', () => ({
  useAugmentUserWithDmActivity: () => (user: unknown) => user,
}));
vi.mock('@core/component/HoverCard', () => ({
  HoverCard: (props: { trigger: JSX.Element }) => <>{props.trigger}</>,
}));
vi.mock('@core/component/UserIcon', () => ({ UserIcon: () => null }));

beforeEach(() => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
  Object.defineProperty(HTMLElement.prototype, 'scrollIntoView', {
    configurable: true,
    value: vi.fn(),
  });
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const nextFrame = () =>
  new Promise((resolve) => requestAnimationFrame(() => resolve(undefined)));

function renderSelector() {
  const [selected, setSelected] = createSignal<WithCustomUserInput[]>([]);
  render(() => (
    <RecipientSelector
      options={() => []}
      selectedOptions={selected()}
      setSelectedOptions={setSelected}
    />
  ));
  const emails = () =>
    selected().map((option) =>
      option.kind === 'custom' ? option.data.email : option.kind
    );
  return {
    input: screen.getByRole<HTMLInputElement>('combobox'),
    emails,
  };
}

describe('RecipientSelector typed addresses', () => {
  it('turns an address ended by a comma into a recipient and clears the input', () => {
    const { input, emails } = renderSelector();
    fireEvent.input(input, { target: { value: 'qa@example.com,' } });
    expect(emails()).toEqual(['qa@example.com']);
    expect(screen.getByText('qa@example.com')).toBeTruthy();
    expect(input.value).toBe('');
  });

  it('adds every address in a pasted list once', () => {
    const { input, emails } = renderSelector();
    fireEvent.input(input, {
      target: { value: 'a@example.com; b@example.com, A@example.com,' },
    });
    expect(emails()).toEqual(['a@example.com', 'b@example.com']);
  });

  it('clears an address that is already a recipient', () => {
    const { input, emails } = renderSelector();
    fireEvent.input(input, { target: { value: 'ana@example.org;' } });
    fireEvent.input(input, { target: { value: 'Ana@example.org;' } });
    expect(emails()).toEqual(['ana@example.org']);
    expect(input.value).toBe('');
  });

  it('keeps an address typed straight after picking a suggestion', async () => {
    const user = userEvent.setup();
    const { input, emails } = renderSelector();
    await user.type(input, 'bob@example.com');
    await screen.findByRole('listbox');
    await user.keyboard('{Enter}carol@example.com,');
    await waitFor(() =>
      expect(emails()).toEqual(['bob@example.com', 'carol@example.com'])
    );
    expect(input.value).toBe('');
  });

  it('keeps the recipients and the text when Enter is pressed on an invalid address', async () => {
    const user = userEvent.setup();
    const { input, emails } = renderSelector();
    fireEvent.input(input, { target: { value: 'qa@example.com,' } });
    await user.type(input, 'notanemail{Enter}');
    expect(emails()).toEqual(['qa@example.com']);
    expect(input.value).toBe('notanemail');
  });

  it('leaves text until a separator ends a complete address', () => {
    const { input, emails } = renderSelector();
    fireEvent.input(input, {
      target: { value: 'a@example.com, b@example.org' },
    });
    fireEvent.input(input, { target: { value: 'a@example.com, b@exa,' } });
    expect(emails()).toEqual([]);
  });
});

describe('RecipientSelector remove buttons', () => {
  it('names the remove button on each recipient, reached by keyboard, and removes only that one with Enter or Space, back in the field', async () => {
    const user = userEvent.setup();
    const { input, emails } = renderSelector();
    fireEvent.input(input, {
      target: { value: 'ann@example.com, bob@example.com, cat@example.com,' },
    });

    input.focus();
    await user.tab({ shift: true });
    expect(document.activeElement).toBe(
      screen.getByRole('button', { name: 'Remove cat@example.com' })
    );
    await user.keyboard('{Enter}');
    expect(emails()).toEqual(['ann@example.com', 'bob@example.com']);
    expect(document.activeElement).toBe(input);

    screen.getByRole('button', { name: 'Remove ann@example.com' }).focus();
    await user.keyboard(' ');
    expect(emails()).toEqual(['bob@example.com']);
    expect(document.activeElement).toBe(input);
    // Let the field's scroll for the changed selection run before cleanup.
    await nextFrame();
  });

  it('moves back to the previous remove button on Shift+Tab with suggestions open', async () => {
    const people = ['ann', 'bob', 'cat', 'dan'].map((name) =>
      recipientEntityMapper('user')({
        id: `macro|${name}@example.com`,
        email: `${name}@example.com`,
        name,
      })
    );
    const [selected, setSelected] = createSignal<WithCustomUserInput[]>(
      people.slice(0, 3)
    );
    render(() => (
      <RecipientSelector
        options={() => people}
        selectedOptions={selected()}
        setSelectedOptions={setSelected}
      />
    ));
    const user = userEvent.setup();
    const names = () =>
      selected().map((option) =>
        option.kind === 'user' ? option.data.name : option.kind
      );

    screen.getByRole('button', { name: 'Remove cat' }).focus();
    await user.keyboard('{Enter}');
    expect(names()).toEqual(['ann', 'bob']);
    // Back in the field, which lists suggestions again.
    await screen.findByRole('listbox');

    await user.tab({ shift: true });
    expect(names()).toEqual(['ann', 'bob']);
    expect(document.activeElement).toBe(
      screen.getByRole('button', { name: 'Remove bob' })
    );
    await nextFrame();
  });

  it('keeps Backspace in an empty field removing the last recipient', async () => {
    const user = userEvent.setup();
    const { input, emails } = renderSelector();
    fireEvent.input(input, {
      target: { value: 'ann@example.com, bob@example.com,' },
    });
    await user.click(input);
    await user.keyboard('{Backspace}');
    expect(emails()).toEqual(['ann@example.com']);
    await nextFrame();
  });
});

describe('RecipientSelector scrolling', () => {
  const recipient = (email: string): WithCustomUserInput => ({
    kind: 'custom',
    id: email,
    data: { id: email, email, invalid: false },
  });

  it('keeps the page where it is when the owner rebuilds the same selection', async () => {
    // Owners often derive the selection from wider state, so an unrelated
    // edit hands back a new array with the same recipients.
    const [revision, setRevision] = createSignal(0);
    const [emails, setEmails] = createSignal(['a@example.com']);
    const selection = () => {
      revision();
      return emails().map(recipient);
    };
    render(() => (
      <RecipientSelector
        options={() => []}
        selectedOptions={selection()}
        setSelectedOptions={(next) =>
          setEmails(
            next.flatMap((option) =>
              option.kind === 'custom' ? [option.data.email] : []
            )
          )
        }
      />
    ));
    const scrollIntoView = vi.mocked(HTMLElement.prototype.scrollIntoView);
    scrollIntoView.mockClear();

    setRevision(1);
    await nextFrame();
    expect(scrollIntoView).not.toHaveBeenCalled();

    setEmails(['a@example.com', 'b@example.com']);
    await nextFrame();
    expect(scrollIntoView).toHaveBeenCalledWith({ block: 'nearest' });
  });
});

describe('RecipientSelector listed people', () => {
  const sam = () => ({
    kind: 'contact' as const,
    id: 'contact-sam',
    data: {
      id: 'contact-sam',
      email: 'sam@example.com',
      name: 'Sam Lee',
      type: 'extracted' as const,
    },
  });

  it('commits the listed person whose address is typed', () => {
    const [selected, setSelected] = createSignal<WithCustomUserInput[]>([]);
    render(() => (
      <RecipientSelector
        options={() => [sam()]}
        selectedOptions={selected()}
        setSelectedOptions={setSelected}
      />
    ));
    const input = screen.getByRole<HTMLInputElement>('combobox');
    fireEvent.input(input, { target: { value: 'SAM@EXAMPLE.COM' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(selected().map((option) => option.id)).toEqual(['contact-sam']);
  });

  it('keeps a chip whose address changes in place', () => {
    const [pool, setPool] = createStore({ choice: sam() });
    render(() => (
      <RecipientSelector
        options={() => [pool.choice]}
        selectedOptions={[pool.choice]}
        setSelectedOptions={() => {}}
      />
    ));
    expect(screen.queryByText('Sam Lee')).not.toBeNull();
    setPool('choice', 'data', 'email', 'sam.new@example.com');
    expect(screen.queryByText('Sam Lee')).not.toBeNull();
  });
});

describe('RecipientSelector when full', () => {
  it('takes no typing and opens no suggestions, but Backspace still removes the chip', async () => {
    const user = userEvent.setup();
    const [selected, setSelected] = createSignal<WithCustomUserInput[]>([
      {
        kind: 'custom',
        id: 'qa@example.com',
        data: { id: 'qa@example.com', email: 'qa@example.com', invalid: false },
      },
    ]);
    render(() => (
      <RecipientSelector
        options={() => [
          recipientEntityMapper('user')({
            id: 'macro|ana@example.com',
            email: 'ana@example.com',
            name: 'Ana',
          }),
        ]}
        selectedOptions={selected()}
        setSelectedOptions={setSelected}
        full={selected().length > 0}
      />
    ));
    const input = screen.getByRole<HTMLInputElement>('combobox');

    await user.click(input);
    await user.keyboard('ana');
    expect(input.value).toBe('');
    expect(screen.queryByRole('listbox')).toBeNull();

    await user.keyboard('{Backspace}');
    expect(selected()).toEqual([]);

    await user.keyboard('ana');
    expect(input.value).toBe('ana');
    expect(await screen.findByRole('listbox')).toBeTruthy();
  });
});

describe('RecipientSelector highlight', () => {
  const person = (name: string) =>
    recipientEntityMapper('user')({
      id: `macro|${name}@example.com`,
      email: `${name}@example.com`,
      name,
    });

  /** A picker over a directory page whose rows and key the test sets, with
   * `added` already in the field and `elsewhere` in the message's other
   * fields, both listed as added. */
  function renderWithPage(
    added: string[] = [],
    elsewhere: CombinedRecipientItem[] = []
  ) {
    const [rows, setRows] = createSignal<CombinedRecipientItem<'user'>[]>([]);
    const [windowKey, setWindowKey] = createSignal<string>();
    const [selected, setSelected] = createSignal<WithCustomUserInput<'user'>[]>(
      added.map(person)
    );
    const [othersAdded, setOthersAdded] = createSignal(elsewhere);
    const source: RecipientSource<'user'> = {
      items: rows,
      loading: () => false,
      error: () => null,
      incomplete: () => false,
      hasNext: () => false,
      windowKey,
      next: async () => {},
      retry: async () => {},
    };
    render(() => (
      <RecipientSelector<'user'>
        createSource={() => source}
        selectedOptions={selected()}
        setSelectedOptions={setSelected}
        openOnFocus={false}
        markAlreadyAdded
        addedElsewhere={othersAdded()}
      />
    ));
    const input = screen.getByRole<HTMLInputElement>('combobox');
    return {
      /** Types the text and lands its first page. */
      async search(text: string, names: string[]) {
        fireEvent.input(input, { target: { value: text } });
        await Promise.resolve();
        setRows(names.map(person));
        setWindowKey(text);
        await Promise.resolve();
      },
      /** The same page read again, as the cache catches up. */
      async reread(names: string[]) {
        setRows(names.map(person));
        await Promise.resolve();
      },
      async press(key: string) {
        fireEvent.keyDown(input, { key });
        await Promise.resolve();
      },
      type: (text: string) =>
        fireEvent.input(input, { target: { value: text } }),
      text: () => input.value,
      /** Another field's recipients change while this list is open. */
      async addElsewhere(names: string[]) {
        setOthersAdded(names.map(person));
        await Promise.resolve();
      },
      picked: () =>
        selected().map((option) =>
          option.kind === 'user' ? option.data.email : option.kind
        ),
    };
  }

  it('highlights the new first row when the same page is read again', async () => {
    const picker = renderWithPage();
    await picker.search('sa', ['sam', 'sara']);
    await picker.reread(['sasha', 'sam', 'sara']);
    await picker.press('Enter');
    expect(picker.picked()).toEqual(['sasha@example.com']);
  });

  it('highlights the first row when the highlighted row leaves the list', async () => {
    const picker = renderWithPage();
    await picker.search('sa', ['sam', 'sara']);
    await picker.reread(['sasha', 'sara']);
    await picker.press('Enter');
    expect(picker.picked()).toEqual(['sasha@example.com']);
  });

  it('keeps a row picked with the arrow keys while it stays listed', async () => {
    const picker = renderWithPage();
    await picker.search('sa', ['sam', 'sara']);
    await picker.press('ArrowDown');
    await picker.reread(['sasha', 'sam', 'sara']);
    await picker.reread(['sasha', 'sam', 'sara', 'saul']);
    await picker.press('Enter');
    expect(picker.picked()).toEqual(['sara@example.com']);
  });

  it('highlights the first row that can be picked below one already added', async () => {
    const picker = renderWithPage(['sam']);
    await picker.search('sa', ['sam']);
    await picker.search('sar', ['sam', 'sara']);
    await picker.press('Enter');
    expect(picker.picked()).toEqual(['sam@example.com', 'sara@example.com']);
  });

  it('lists a person already in another field as added and highlights the row after it', async () => {
    const picker = renderWithPage([], [person('sam')]);
    await picker.search('sa', ['sam', 'sara']);
    await picker.press('Enter');
    expect(picker.picked()).toEqual(['sara@example.com']);
  });

  it('knows a person in another field by the address typed there', async () => {
    const typed = recipientEntityMapper('custom')({
      id: 'sam@example.com',
      email: 'Sam@example.com',
      invalid: false,
    });
    const picker = renderWithPage([], [typed]);
    await picker.search('sa', ['sam', 'sara']);
    await picker.press('Enter');
    expect(picker.picked()).toEqual(['sara@example.com']);
  });

  it('opens on the first row that can be picked when the arrow key opens the list', async () => {
    const picker = renderWithPage([], [person('sam')]);
    await picker.reread(['sam', 'sara']);
    await picker.press('ArrowDown');
    await picker.press('Enter');
    expect(picker.picked()).toEqual(['sara@example.com']);
  });

  it('moves the highlight off a person added in another field while the list is open', async () => {
    const picker = renderWithPage();
    await picker.search('sa', ['sam', 'sara']);
    await picker.addElsewhere(['sam']);
    await picker.press('Enter');
    expect(picker.picked()).toEqual(['sara@example.com']);
  });

  it('clears an address typed in full that another field already has', () => {
    const picker = renderWithPage([], [person('ana')]);
    picker.type('ana@example.com;');
    expect(picker.picked()).toEqual([]);
    expect(picker.text()).toBe('');
  });
});
