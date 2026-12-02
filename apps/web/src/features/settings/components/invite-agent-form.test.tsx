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

it('shows the first letter of the name as the picture, and adds the agent with that name', () => {
  const onSubmit = vi.fn();
  const noop = () => {};
  const view = render(() => (
    <InviteAgentForm
      offer={{
        vcpus: 4,
        memoryGb: 8,
        diskGb: 100,
        soldOut: false,
        quote: {
          amount: 4000,
          currency: 'usd',
          interval: 'month',
          priceId: 'price_computer',
        },
      }}
      offerUpdatedAt={1}
      offerFailed={false}
      onRetryOffer={noop}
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
  // The one computer, with its specs and price.
  expect(
    screen.getByText('4 vCPU · 8 GB · 100 GB · $40.00/month')
  ).toBeTruthy();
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
  expect(onSubmit).toHaveBeenCalledWith({
    name: '小明',
    jobDescription: '',
    personality: '',
    avatarUrl: null,
    purchaseKey: 'example',
  });
});

it('adds Macronaught when the name is left as it starts', () => {
  const onSubmit = vi.fn();
  const noop = () => {};
  render(() => (
    <InviteAgentForm
      offer={{
        vcpus: 4,
        memoryGb: 8,
        diskGb: 100,
        soldOut: false,
        quote: {
          amount: 4000,
          currency: 'usd',
          interval: 'month',
          priceId: 'price_computer',
        },
      }}
      offerUpdatedAt={1}
      offerFailed={false}
      onRetryOffer={noop}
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
  expect(onSubmit).toHaveBeenCalledWith({
    name: 'Macronaught',
    jobDescription: '',
    personality: '',
    avatarUrl: null,
    purchaseKey: 'example',
  });
});

it('starts from the name a retry passes in, such as after Update card', () => {
  const noop = () => {};
  const view = render(() => (
    <InviteAgentForm
      offer={{
        vcpus: 4,
        memoryGb: 8,
        diskGb: 100,
        soldOut: false,
        quote: {
          amount: 4000,
          currency: 'usd',
          interval: 'month',
          priceId: 'price_computer',
        },
      }}
      offerUpdatedAt={1}
      offerFailed={false}
      onRetryOffer={noop}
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
      offer={{
        vcpus: 4,
        memoryGb: 8,
        diskGb: 100,
        soldOut: false,
        quote: {
          amount: 4000,
          currency: 'usd',
          interval: 'month',
          priceId: 'price_computer',
        },
      }}
      offerUpdatedAt={1}
      offerFailed={false}
      onRetryOffer={noop}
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

it('says computers are sold out when Add is pressed with none for sale', () => {
  const scrolled = vi.fn();
  Element.prototype.scrollIntoView = scrolled;
  const onSubmit = vi.fn();
  const noop = () => {};
  render(() => (
    <InviteAgentForm
      offer={{
        vcpus: 4,
        memoryGb: 8,
        diskGb: 100,
        soldOut: true,
        quote: {
          amount: 4000,
          currency: 'usd',
          interval: 'month',
          priceId: 'price_computer',
        },
      }}
      offerUpdatedAt={1}
      offerFailed={false}
      onRetryOffer={noop}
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
    screen.queryByText('Computers are sold out right now. Try again later.')
  ).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: 'Add agent' }));
  expect(
    screen.getByText('Computers are sold out right now. Try again later.')
  ).toBeTruthy();
  expect(scrolled).toHaveBeenCalled();
  expect(onSubmit).not.toHaveBeenCalled();
});

it('shows the live price alongside the fixed label when a quote is paid', () => {
  const noop = () => {};
  const [amount, setAmount] = createSignal<number>();
  render(() => (
    <InviteAgentForm
      offer={
        amount() === undefined
          ? undefined
          : {
              vcpus: 4,
              memoryGb: 8,
              diskGb: 100,
              soldOut: false,
              quote: {
                amount: amount() ?? 0,
                currency: 'usd',
                interval: 'month',
                priceId: 'price_computer',
              },
            }
      }
      offerUpdatedAt={1}
      offerFailed={false}
      onRetryOffer={noop}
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

it('reads a computer with no room as sold out until the offer is read again', () => {
  Element.prototype.scrollIntoView = vi.fn();
  const noop = () => {};
  const [state, setState] = createSignal<
    { kind: 'editing' } | { kind: 'no_room'; at: number }
  >({ kind: 'editing' });
  const [offerUpdatedAt, setOfferUpdatedAt] = createSignal(1);
  render(() => (
    <InviteAgentForm
      offer={{
        vcpus: 4,
        memoryGb: 8,
        diskGb: 100,
        soldOut: false,
        quote: {
          amount: 4000,
          currency: 'usd',
          interval: 'month',
          priceId: 'price_computer',
        },
      }}
      offerUpdatedAt={offerUpdatedAt()}
      offerFailed={false}
      onRetryOffer={noop}
      state={state()}
      purchaseKey="example"
      onCancel={noop}
      onSubmit={noop}
      onRetryStart={noop}
      onEdit={noop}
      onBilling={noop}
    />
  ));

  setState({ kind: 'no_room', at: 1_000 });
  expect(screen.getByText('4 vCPU · 8 GB · 100 GB · Sold out')).toBeTruthy();
  expect(
    screen.getByText(
      'No room for a computer right now. Nothing was charged. Try again later.'
    )
  ).toBeTruthy();
  expect(screen.getByRole('button', { name: 'Add agent' })).toBeTruthy();

  // An offer read that answered before the refusal says nothing new.
  setOfferUpdatedAt(999);
  expect(screen.getByText('4 vCPU · 8 GB · 100 GB · Sold out')).toBeTruthy();

  // A read answered from the refusal's own millisecond on started after the
  // server refused, and it says there is room again.
  setOfferUpdatedAt(1_000);
  expect(
    screen.getByText('4 vCPU · 8 GB · 100 GB · $40.00/month')
  ).toBeTruthy();
  expect(screen.queryByText(/No room for a computer/)).toBeNull();
  expect(
    screen.getByRole('button', { name: 'Add agent · $40.00/month' })
  ).toBeTruthy();
});
