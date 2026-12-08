import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, describe, expect, it } from 'vitest';
import { CompanyDomainList } from './company-domain-property';
import { ContactEmailEditor } from './contact-email-editor';
import { ContactEmailList } from './contact-email-property';
import { createValueChange } from './value-change';

afterEach(cleanup);

describe('ContactEmailList', () => {
  it('renders the primary address first with no Primary badge', () => {
    render(() => (
      <ContactEmailList
        emails={[
          'second@example.com',
          'first@example.com',
          'third@example.com',
        ]}
        primary="first@example.com"
        manageable
        companyEmail={undefined}
        change={async () => {}}
        errorMessage={() => 'error'}
      />
    ));

    const group = screen.getByRole('group', { name: 'Email' });
    const addressButtons = screen.getAllByRole('button', {
      name: /^Email options for /,
    });
    expect(addressButtons.map((button) => button.textContent?.trim())).toEqual([
      'first@example.com',
      'second@example.com',
      'third@example.com',
    ]);
    expect(group.textContent).not.toContain('Primary');
    expect(
      screen.queryByRole('button', { name: 'Make first@example.com primary' })
    ).toBeNull();
    expect(
      screen.getByRole('button', { name: 'Make second@example.com primary' })
    ).toBeTruthy();
    expect(
      screen.getByRole('button', { name: 'Make third@example.com primary' })
    ).toBeTruthy();
  });

  it('moves the chosen address to the top and keeps focus on it after Make primary', async () => {
    const [emails, setEmails] = createSignal([
      'first@example.com',
      'second@example.com',
      'third@example.com',
    ]);
    const [primary, setPrimary] = createSignal<string>('first@example.com');

    render(() => (
      <ContactEmailList
        emails={emails()}
        primary={primary()}
        manageable
        companyEmail={undefined}
        change={async (email, kind) => {
          if (kind === 'primary') {
            setPrimary(email);
            setEmails((list) => [
              email,
              ...list.filter((item) => item !== email),
            ]);
          }
        }}
        errorMessage={() => 'error'}
      />
    ));

    const makePrimary = screen.getByRole('button', {
      name: 'Make third@example.com primary',
    });
    fireEvent.click(makePrimary);

    await waitFor(() => {
      const addressButtons = screen.getAllByRole('button', {
        name: /^Email options for /,
      });
      expect(
        addressButtons.map((button) => button.textContent?.trim())
      ).toEqual([
        'third@example.com',
        'first@example.com',
        'second@example.com',
      ]);
      expect(document.activeElement).toBe(addressButtons[0]);
    });

    expect(
      screen.queryByRole('button', { name: 'Make third@example.com primary' })
    ).toBeNull();
    expect(
      screen.getByRole('button', { name: 'Make first@example.com primary' })
    ).toBeTruthy();
  });
});

describe('ContactEmailEditor', () => {
  it('renders the primary address first with no Primary badge and moves a promoted address to the top', async () => {
    const originalObserver = globalThis.IntersectionObserver;
    class TestIntersectionObserver implements IntersectionObserver {
      readonly root = null;
      readonly rootMargin = '';
      readonly scrollMargin = '';
      readonly thresholds: readonly number[] = [];
      observe() {}
      disconnect() {}
      unobserve() {}
      takeRecords(): IntersectionObserverEntry[] {
        return [];
      }
    }
    globalThis.IntersectionObserver = TestIntersectionObserver;

    try {
      const [emails, setEmails] = createSignal([
        'second@example.com',
        'first@example.com',
      ]);
      const [primary, setPrimary] = createSignal<string>('first@example.com');

      render(() => {
        const request = createValueChange<'add' | 'remove' | 'primary'>(
          async (email, kind) => {
            if (kind === 'primary') {
              setPrimary(email);
              setEmails((list) => [
                email,
                ...list.filter((item) => item !== email),
              ]);
            }
          },
          () => 'error'
        );
        return (
          <ContactEmailEditor
            emails={emails()}
            primary={primary()}
            manageable
            companyEmail={undefined}
            request={request}
            onClose={() => {}}
          />
        );
      });

      const list = screen.getByRole('list', { name: 'Email' });
      expect(
        screen.getAllByRole('listitem').map((item) => item.textContent?.trim())
      ).toEqual(['first@example.com', 'second@example.com']);
      expect(list.textContent).not.toContain('Primary');

      fireEvent.click(
        screen.getByRole('button', { name: 'Make second@example.com primary' })
      );

      await waitFor(() => {
        expect(
          screen
            .getAllByRole('listitem')
            .map((item) => item.textContent?.trim())
        ).toEqual(['second@example.com', 'first@example.com']);
      });

      expect(
        screen.queryByRole('button', {
          name: 'Make second@example.com primary',
        })
      ).toBeNull();
      expect(
        screen.getByRole('button', { name: 'Make first@example.com primary' })
      ).toBeTruthy();
    } finally {
      globalThis.IntersectionObserver = originalObserver;
    }
  });
});

describe('CompanyDomainList', () => {
  it('renders the primary domain first with no Primary badge', () => {
    render(() => (
      <CompanyDomainList
        domains={['primary.example', 'secondary.example']}
        change={async () => {}}
        errorMessage={() => 'error'}
      />
    ));

    const group = screen.getByRole('group', { name: 'Domains' });
    const domainButtons = screen.getAllByRole('button', {
      name: /^Domain options for /,
    });
    expect(domainButtons.map((button) => button.textContent?.trim())).toEqual([
      'primary.example',
      'secondary.example',
    ]);
    expect(group.textContent).not.toContain('Primary');
  });
});
