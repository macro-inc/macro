import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { InviteAgentForm } from './invite-agent-form';

beforeEach(() => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  // jsdom has no scrollIntoView; a test that stubs it removes it here.
  Reflect.deleteProperty(Element.prototype, 'scrollIntoView');
});

it('shows the first letter of the name as the picture, and adds the agent with that name and size', () => {
  const onSubmit = vi.fn();
  const noop = () => {};
  const view = render(() => (
    <InviteAgentForm
      offers={[
        {
          size: 'standard',
          vcpus: 4,
          memoryGb: 8,
          diskGb: 100,
          soldOut: false,
          quote: {
            size: 'standard',
            amount: 4000,
            currency: 'usd',
            interval: 'month',
            priceId: 'price_standard',
          },
        },
      ]}
      offersFailed={false}
      onRetryOffers={noop}
      state={{ kind: 'editing' }}
      purchaseKey="example"
      onCancel={noop}
      onSubmit={onSubmit}
      onRetryStart={noop}
      onEdit={noop}
      onBilling={noop}
    />
  ));
  const name = screen.getByRole('textbox', { name: 'Name it' });
  const picture = () =>
    view.container.querySelector('[data-slot="avatar"]')?.textContent;
  // A new invite starts named Macronaught, which the admin can keep or change.
  expect((name as HTMLInputElement).value).toBe('Macronaught');
  expect(picture()).toBe('M');
  // What Add charges for is said before anything is bought, in one line.
  expect(
    screen.getByText(
      "Its own computer, always on. $40.00/month is added to your team subscription, prorated for the rest of this billing period. The agent's seat costs nothing extra."
    )
  ).toBeTruthy();

  fireEvent.input(name, { target: { value: 'ada' } });
  expect(picture()).toBe('A');
  // One letter, however many words the name has.
  fireEvent.input(name, { target: { value: 'Ada Lovelace' } });
  expect(picture()).toBe('A');
  // Renaming redraws it.
  fireEvent.input(name, { target: { value: '  Émile Zola' } });
  expect(picture()).toBe('É');
  // A letter outside the BMP stays whole.
  fireEvent.input(name, { target: { value: '𝓩ed' } });
  expect(picture()).toBe('𝓩');
  fireEvent.input(name, { target: { value: '👩‍💻 Dev' } });
  expect(picture()).toBe('👩‍💻');
  fireEvent.input(name, { target: { value: '小明' } });
  expect(picture()).toBe('小');

  fireEvent.click(
    screen.getByRole('button', { name: 'Add agent · $40.00/month' })
  );
  expect(onSubmit).toHaveBeenCalledWith(
    {
      name: '小明',
      jobDescription: '',
      personality: '',
      size: 'standard',
      avatarUrl: null,
      purchaseKey: 'example',
    },
    'standard'
  );
});

it('adds Macronaught when the name is left as it starts', () => {
  const onSubmit = vi.fn();
  const noop = () => {};
  render(() => (
    <InviteAgentForm
      offers={[
        {
          size: 'standard',
          vcpus: 4,
          memoryGb: 8,
          diskGb: 100,
          soldOut: false,
          quote: {
            size: 'standard',
            amount: 4000,
            currency: 'usd',
            interval: 'month',
            priceId: 'price_standard',
          },
        },
      ]}
      offersFailed={false}
      onRetryOffers={noop}
      state={{ kind: 'editing' }}
      purchaseKey="example"
      onCancel={noop}
      onSubmit={onSubmit}
      onRetryStart={noop}
      onEdit={noop}
      onBilling={noop}
    />
  ));
  fireEvent.click(
    screen.getByRole('button', { name: 'Add agent · $40.00/month' })
  );
  expect(onSubmit).toHaveBeenCalledWith(
    {
      name: 'Macronaught',
      jobDescription: '',
      personality: '',
      size: 'standard',
      avatarUrl: null,
      purchaseKey: 'example',
    },
    'standard'
  );
});

it('starts from the name a retry passes in, such as after Update card', () => {
  const noop = () => {};
  const view = render(() => (
    <InviteAgentForm
      offers={[
        {
          size: 'standard',
          vcpus: 4,
          memoryGb: 8,
          diskGb: 100,
          soldOut: false,
          quote: {
            size: 'standard',
            amount: 4000,
            currency: 'usd',
            interval: 'month',
            priceId: 'price_standard',
          },
        },
      ]}
      offersFailed={false}
      onRetryOffers={noop}
      state={{ kind: 'editing' }}
      purchaseKey="example"
      initialName="Émile Zola"
      onCancel={noop}
      onSubmit={noop}
      onRetryStart={noop}
      onEdit={noop}
      onBilling={noop}
    />
  ));
  expect(
    (screen.getByRole('textbox', { name: 'Name it' }) as HTMLInputElement).value
  ).toBe('Émile Zola');
  expect(
    view.container.querySelector('[data-slot="avatar"]')?.textContent
  ).toBe('É');
});

it('marks the name instead of adding when it is cleared', () => {
  const onSubmit = vi.fn();
  const noop = () => {};
  render(() => (
    <InviteAgentForm
      offers={[
        {
          size: 'standard',
          vcpus: 4,
          memoryGb: 8,
          diskGb: 100,
          soldOut: false,
          quote: {
            size: 'standard',
            amount: 4000,
            currency: 'usd',
            interval: 'month',
            priceId: 'price_standard',
          },
        },
      ]}
      offersFailed={false}
      onRetryOffers={noop}
      state={{ kind: 'editing' }}
      purchaseKey="example"
      onCancel={noop}
      onSubmit={onSubmit}
      onRetryStart={noop}
      onEdit={noop}
      onBilling={noop}
    />
  ));
  const name = screen.getByRole('textbox', { name: 'Name it' });
  fireEvent.input(name, { target: { value: '' } });
  fireEvent.click(
    screen.getByRole('button', { name: 'Add agent · $40.00/month' })
  );
  expect(onSubmit).not.toHaveBeenCalled();
  expect(name.getAttribute('aria-invalid')).toBe('true');
  expect(screen.getByText('Give your agent a name to continue.')).toBeTruthy();
  expect(document.activeElement).toBe(name);
});

it('says every size is sold out when Add is pressed with none for sale', () => {
  const scrolled = vi.fn();
  Element.prototype.scrollIntoView = scrolled;
  const onSubmit = vi.fn();
  const noop = () => {};
  render(() => (
    <InviteAgentForm
      offers={[
        {
          size: 'standard',
          vcpus: 4,
          memoryGb: 8,
          diskGb: 100,
          soldOut: true,
          quote: {
            size: 'standard',
            amount: 4000,
            currency: 'usd',
            interval: 'month',
            priceId: 'price_standard',
          },
        },
      ]}
      offersFailed={false}
      onRetryOffers={noop}
      state={{ kind: 'editing' }}
      purchaseKey="example"
      onCancel={noop}
      onSubmit={onSubmit}
      onRetryStart={noop}
      onEdit={noop}
      onBilling={noop}
    />
  ));
  fireEvent.input(screen.getByRole('textbox', { name: 'Name it' }), {
    target: { value: 'Ada' },
  });
  expect(
    screen.queryByText(
      'Every computer size is sold out right now. Try again later.'
    )
  ).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: 'Add agent' }));
  expect(
    screen.getByText(
      'Every computer size is sold out right now. Try again later.'
    )
  ).toBeTruthy();
  expect(scrolled).toHaveBeenCalled();
  expect(onSubmit).not.toHaveBeenCalled();
});

it('shows the live price alongside the fixed label when a quote is paid', () => {
  const noop = () => {};
  const [amount, setAmount] = createSignal<number>();
  render(() => (
    <InviteAgentForm
      offers={
        amount() === undefined
          ? undefined
          : [
              {
                size: 'standard',
                vcpus: 4,
                memoryGb: 8,
                diskGb: 100,
                soldOut: false,
                quote: {
                  size: 'standard',
                  amount: amount() ?? 0,
                  currency: 'usd',
                  interval: 'month',
                  priceId: 'price_standard',
                },
              },
            ]
      }
      offersFailed={false}
      onRetryOffers={noop}
      state={{ kind: 'editing' }}
      purchaseKey="example"
      onCancel={noop}
      onSubmit={noop}
      onRetryStart={noop}
      onEdit={noop}
      onBilling={noop}
    />
  ));
  const add = screen.getByRole('button', { name: 'Add agent' });
  const longName = 'Research and knowledge management assistant';
  const name = screen.getByRole('textbox', { name: 'Name it' });
  fireEvent.input(name, { target: { value: longName } });
  expect(add.textContent).toBe('Add agent');

  setAmount(2000);
  expect(add.textContent).toBe('Add agent · $20.00/month');

  setAmount(3250);
  expect(add.textContent).toBe('Add agent · $32.50/month');

  setAmount(0);
  expect(add.textContent).toBe('Add agent');
  expect(name).toHaveProperty('value', longName);
});

it('runs the agent on one of your own computers, skipping those that cannot', () => {
  const onSubmit = vi.fn();
  const noop = () => {};
  render(() => (
    <InviteAgentForm
      offers={[]}
      offersFailed={false}
      onRetryOffers={noop}
      hosts={[
        {
          harnessId: 'laptop',
          name: 'Laptop',
          connected: false,
          experimental: false,
          eligibility: { ok: false, reason: 'offline' },
        },
        {
          harnessId: 'desktop',
          name: 'Desktop',
          connected: true,
          experimental: false,
          eligibility: { ok: true },
        },
      ]}
      state={{ kind: 'editing' }}
      purchaseKey="example"
      onCancel={noop}
      onSubmit={onSubmit}
      onRetryStart={noop}
      onEdit={noop}
      onBilling={noop}
    />
  ));

  fireEvent.click(screen.getByRole('radio', { name: /My own computer/ }));
  const laptop = screen.getByRole('radio', { name: /Laptop/ });
  expect((laptop as HTMLInputElement).disabled).toBe(true);
  expect(screen.getByText('Offline')).toBeTruthy();
  expect(
    (screen.getByRole('radio', { name: /Desktop/ }) as HTMLInputElement).checked
  ).toBe(true);
  // What running it on your computer means is said before Add.
  expect(screen.getByText(/locked-down container/)).toBeTruthy();

  fireEvent.click(screen.getByRole('button', { name: 'Add agent' }));
  expect(onSubmit).toHaveBeenCalledWith(
    expect.objectContaining({
      name: 'Macronaught',
      computer: { kind: 'own', harnessId: 'desktop' },
    }),
    undefined
  );
  expect(onSubmit.mock.calls[0]?.[0]).not.toHaveProperty('size');
});

it('offers only a Macro computer when you have no machines to offer', () => {
  const noop = () => {};
  render(() => (
    <InviteAgentForm
      offers={undefined}
      offersFailed={false}
      onRetryOffers={noop}
      hosts={[]}
      state={{ kind: 'editing' }}
      purchaseKey="example"
      onCancel={noop}
      onSubmit={noop}
      onRetryStart={noop}
      onEdit={noop}
      onBilling={noop}
    />
  ));
  expect(screen.queryByRole('radio', { name: /My own computer/ })).toBeNull();
});

it('keeps a Macro computer that did not start, and hides a declined card on your own computer', () => {
  const noop = () => {};
  Element.prototype.scrollIntoView = vi.fn();
  const [state, setState] = createSignal<
    Parameters<typeof InviteAgentForm>[0]['state']
  >({ kind: 'declined' });
  const hosts = [
    {
      harnessId: 'desktop',
      name: 'Desktop',
      connected: true,
      experimental: false,
      eligibility: { ok: true },
    },
  ];
  render(() => (
    <InviteAgentForm
      offers={[]}
      offersFailed={false}
      onRetryOffers={noop}
      hosts={hosts}
      state={state()}
      purchaseKey="example"
      onCancel={noop}
      onSubmit={noop}
      onRetryStart={noop}
      onEdit={noop}
      onBilling={noop}
    />
  ));
  expect(screen.getByText(/Your card was declined/)).toBeTruthy();
  fireEvent.click(screen.getByRole('radio', { name: /My own computer/ }));
  expect(screen.queryByText(/Your card was declined/)).toBeNull();

  // A computer that didn't start is started again by Add, so the choice
  // of where it runs is gone until then.
  setState({
    kind: 'not_started',
    agent: {
      userId: 'macro|a@agents.macro.invalid',
      teamId: 'team-1',
      name: 'Ada',
      jobDescription: '',
      personality: '',
      createdBy: 'macro|admin@example.com',
      computerId: 'computer-1',
      status: 'failed',
      createdAt: '2026-11-30T16:22:03Z',
    },
  });
  expect(screen.queryByRole('radio', { name: /My own computer/ })).toBeNull();
});

it("says when your own computers couldn't be checked, with Try again", () => {
  const noop = () => {};
  const onRetryHosts = vi.fn();
  render(() => (
    <InviteAgentForm
      offers={[]}
      offersFailed={false}
      onRetryOffers={noop}
      hostsFailed
      onRetryHosts={onRetryHosts}
      state={{ kind: 'editing' }}
      purchaseKey="example"
      onCancel={noop}
      onSubmit={noop}
      onRetryStart={noop}
      onEdit={noop}
      onBilling={noop}
    />
  ));
  expect(screen.getByText("Couldn't check your own computers.")).toBeTruthy();
  fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
  expect(onRetryHosts).toHaveBeenCalled();
});
