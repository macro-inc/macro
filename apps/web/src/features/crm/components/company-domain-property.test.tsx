import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { afterEach, expect, it, vi } from 'vitest';
import type { CompanyDomainChange } from '../core/company';
import { CompanyDomainList } from './company-domain-property';

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

function renderDomains(refuseFirst = false) {
  vi.stubGlobal(
    'IntersectionObserver',
    class {
      constructor(
        private callback: (entries: { isIntersecting: boolean }[]) => void
      ) {}
      observe() {
        this.callback([{ isIntersecting: true }]);
      }
      disconnect() {}
    }
  );
  const change = vi.fn(
    async (_domain: string, _change: CompanyDomainChange) => {}
  );
  if (refuseFirst) change.mockRejectedValueOnce(new Error('taken'));
  render(() => (
    <CompanyDomainList
      domains={['initech.com']}
      change={change}
      errorMessage={() => 'Could not save'}
      copyLink={async () => true}
    />
  ));
  return { change };
}

async function openAddDomain() {
  await userEvent.click(screen.getByRole('button', { name: 'Add domain' }));
  return (await screen.findByRole('textbox', {
    name: 'Domain',
  })) as HTMLInputElement;
}

const addButton = () => screen.getByRole('button', { name: 'Add' });

it('takes the domain of a pasted website address', async () => {
  const { change } = renderDomains();
  const field = await openAddDomain();

  await userEvent.click(field);
  await userEvent.paste('https://www.Globex.com/about?ref=ad#team');

  expect(field.value).toBe('globex.com');
  await userEvent.keyboard('{Enter}');
  expect(change).toHaveBeenCalledExactlyOnceWith('globex.com', 'add');
});

it('adds the domain of a typed website address', async () => {
  const { change } = renderDomains();
  const field = await openAddDomain();

  await userEvent.type(field, 'https://globex.com/{Enter}');

  expect(change).toHaveBeenCalledExactlyOnceWith('globex.com', 'add');
});

// A phone keyboard or autocorrect enters text without a Space keydown.
it('takes no space entered into the domain', async () => {
  const { change } = renderDomains();
  const field = await openAddDomain();

  fireEvent.input(field, { target: { value: 'globex corp.com' } });
  expect(field.value).toBe('globexcorp.com');

  await userEvent.type(field, '{Enter}');
  expect(change).toHaveBeenCalledExactlyOnceWith('globexcorp.com', 'add');
});

it('keeps the caret where a dropped space was typed', async () => {
  renderDomains();
  const field = await openAddDomain();

  field.value = 'glo bex.com';
  field.setSelectionRange(4, 4);
  fireEvent.input(field);

  expect(field.value).toBe('globex.com');
  expect(field.selectionStart).toBe(3);
});

it('drops a space from an input method’s text once it is confirmed', async () => {
  renderDomains();
  const field = await openAddDomain();

  fireEvent.input(field, {
    target: { value: 'globex corp.com' },
    isComposing: true,
  });
  expect(field.value).toBe('globex corp.com');

  fireEvent.compositionEnd(field);
  expect(field.value).toBe('globexcorp.com');
});

it('marks a value no domain can have as it is typed, and never adds it', async () => {
  const { change } = renderDomains();
  const field = await openAddDomain();

  await userEvent.type(field, 'globex_corp.com');

  expect(field.getAttribute('aria-invalid')).toBe('true');
  const message = field.getAttribute('aria-describedby');
  expect(message && document.getElementById(message)).toBeTruthy();
  expect(addButton().getAttribute('aria-disabled')).toBe('true');
  await userEvent.keyboard('{Enter}');
  expect(change).not.toHaveBeenCalled();
});

it('keeps Add disabled on an unfinished domain and says why once it is pressed', async () => {
  const { change } = renderDomains();
  const field = await openAddDomain();

  await userEvent.type(field, 'globex');

  expect(field.getAttribute('aria-invalid')).toBeNull();
  expect(screen.queryByRole('alert')).toBeNull();
  expect(addButton().getAttribute('aria-disabled')).toBe('true');

  await userEvent.keyboard('{Enter}');

  expect(field.getAttribute('aria-invalid')).toBe('true');
  expect(screen.getByRole('alert')).toBeTruthy();
  expect(change).not.toHaveBeenCalled();

  await userEvent.type(field, '.com');

  expect(field.getAttribute('aria-invalid')).toBeNull();
  expect(addButton().getAttribute('aria-disabled')).toBeNull();
  await userEvent.keyboard('{Enter}');
  expect(change).toHaveBeenCalledExactlyOnceWith('globex.com', 'add');
});

it('adds nothing for a blank domain', async () => {
  const { change } = renderDomains();
  const field = await openAddDomain();

  expect(addButton().getAttribute('aria-disabled')).toBe('true');
  await userEvent.type(field, '   {Enter}');

  expect(change).not.toHaveBeenCalled();
});

it('drops a refusal once another website is pasted over the domain', async () => {
  renderDomains(true);
  const field = await openAddDomain();
  await userEvent.type(field, 'globex.com{Enter}');
  expect(await screen.findByRole('alert')).toBeTruthy();

  await userEvent.tripleClick(field);
  await userEvent.paste('https://initech.io/about');

  expect(field.value).toBe('initech.io');
  expect(screen.queryByRole('alert')).toBeNull();
});
