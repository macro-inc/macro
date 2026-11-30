import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { createComponent, createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { Tabs, type TabsTouchStyle } from './Tabs';

const device = vi.hoisted(() => ({ touch: false }));
vi.mock('@core/mobile/isTouchDevice', () => ({
  isTouchDevice: () => device.touch,
}));

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

it.each([undefined, 'choices', 'choices-filled'] as const)(
  'switches a controlled %s value by its visible label',
  (variant) => {
    const [value, setValue] = createSignal<'all' | 'recent' | 'threads'>('all');
    render(() => (
      <>
        <Tabs
          aria-label="Conversation view"
          variant={variant}
          options={[
            { value: 'all', label: 'All' },
            {
              value: 'recent',
              label: 'Recent',
              tooltip: 'Recently updated conversations',
            },
            { value: 'threads', label: 'Threads' },
          ]}
          value={value()}
          onChange={setValue}
        />
        <p>Current view: {value()}</p>
      </>
    ));

    expect(
      screen
        .getByRole('radio', { name: 'Recent' })
        .getAttribute('aria-description')
    ).toBe('Recently updated conversations');
    fireEvent.click(screen.getByText('Recent', { exact: true }));
    expect(screen.getByText('Current view: recent')).toBeTruthy();
    expect(
      screen.getByRole('radio', { name: 'Recent', checked: true })
    ).toBeTruthy();
    expect(
      screen.getByRole('radio', { name: 'All', checked: false })
    ).toBeTruthy();

    fireEvent.click(screen.getByText('Threads', { exact: true }));
    expect(screen.getByText('Current view: threads')).toBeTruthy();
  }
);

it('keeps icon-only options named by their labels', () => {
  const [value, setValue] = createSignal<'messages' | 'files'>('messages');
  const Icon = (props: { class?: string }) => <svg class={props.class} />;
  render(() => (
    <Tabs
      aria-label="Channel sections"
      iconOnly
      options={[
        { value: 'messages', label: 'Messages', icon: Icon },
        { value: 'files', label: 'Attachments', icon: Icon },
      ]}
      value={value()}
      onChange={setValue}
    />
  ));

  fireEvent.click(screen.getByRole('radio', { name: 'Attachments' }));
  expect(value()).toBe('files');
});

it('does not select a disabled option', () => {
  const [value, setValue] = createSignal<'team' | 'personal'>('personal');
  render(() => (
    <Tabs
      aria-label="Owner"
      options={[
        { value: 'team', label: 'Team', disabled: true },
        { value: 'personal', label: 'Personal' },
      ]}
      value={value()}
      onChange={setValue}
    />
  ));

  fireEvent.click(screen.getByText('Team', { exact: true }));
  expect(value()).toBe('personal');
});

// Kobalte's sliding indicator measures the selected option.
const stubResizeObserver = () =>
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );

it('slides the composer mode switch along its track on desktop', () => {
  stubResizeObserver();
  const [value, setValue] = createSignal<'chat' | 'code'>('chat');
  render(() => (
    <Tabs
      aria-label="Conversation mode"
      variant="track"
      options={[
        { value: 'chat', label: 'Chat' },
        { value: 'code', label: 'Code' },
      ]}
      value={value()}
      onChange={setValue}
    />
  ));

  fireEvent.click(screen.getByText('Code', { exact: true }));
  expect(value()).toBe('code');
  expect(document.querySelector('[role=presentation]')).not.toBeNull();
});

describe('on touch', () => {
  beforeEach(() => {
    device.touch = true;
    stubResizeObserver();
  });
  afterEach(() => {
    device.touch = false;
  });

  const renderTouch = (touch: TabsTouchStyle | undefined) => {
    const [value, setValue] = createSignal<'available' | 'unavailable'>(
      'available'
    );
    render(() => (
      <Tabs
        aria-label="Availability type"
        touch={touch}
        options={[
          {
            value: 'available',
            label: 'Available',
            tooltip: 'Within bookable hours',
          },
          { value: 'unavailable', label: 'Unavailable' },
        ]}
        value={value()}
        onChange={setValue}
      />
    ));
    fireEvent.click(screen.getByText('Unavailable', { exact: true }));
    return {
      value,
      slidingPill: () => document.querySelector('[role=presentation]'),
      groupedFrame: () =>
        document.querySelector('.overflow-hidden.border-edge-button'),
    };
  };

  it.each([
    { touch: undefined, slides: true },
    { touch: 'pills' as const, slides: false },
    { touch: 'grouped' as const, slides: false },
  ])('selects with touch=$touch, sliding pill: $slides', (row) => {
    const { value, slidingPill, groupedFrame } = renderTouch(row.touch);
    expect(value()).toBe('unavailable');
    expect(
      screen
        .getByRole('radio', { name: 'Available' })
        .getAttribute('aria-description')
    ).toBe('Within bookable hours');
    expect(
      screen.getByRole('radio', { name: 'Unavailable', checked: true })
    ).toBeTruthy();
    expect(slidingPill() !== null).toBe(row.slides);
    if (row.touch === 'grouped') {
      expect(groupedFrame()?.classList.contains('p-0')).toBe(true);
      expect(groupedFrame()?.classList.contains('p-0.5')).toBe(false);
    }
  });
});

it('accepts a getter-only omitted ref without assigning into props', () => {
  device.touch = false;
  const props = {
    'aria-label': 'Choice',
    options: [{ value: 'first', label: 'First' }],
    value: 'first',
    onChange: () => undefined,
    get ref() {
      return undefined;
    },
  };
  render(() => createComponent(Tabs, props));
});

it.each([
  undefined,
  'pill',
  'inset',
  'segmented',
  'pills',
  'grouped',
  'track',
] as const)(
  'keeps label-priority metadata accessible without expanding outer controls (%s)',
  (treatment) => {
    device.touch = treatment !== undefined && treatment !== 'track';
    const display =
      treatment === 'track'
        ? { variant: 'track' as const }
        : { touch: treatment };
    stubResizeObserver();
    const [value, setValue] = createSignal<'overview' | 'changes'>('overview');
    const [totals, setTotals] = createSignal('+1234 −567');
    render(() => (
      <Tabs
        {...display}
        aria-label="Pull request sections"
        fullWidth
        options={[
          { value: 'overview', label: 'Overview' },
          {
            value: 'changes',
            label: 'Changes',
            prioritizeLabel: true,
            tooltip: 'File changes',
            accessory: <span>{totals()}</span>,
          },
        ]}
        value={value()}
        onChange={setValue}
      />
    ));

    const control = screen.getByRole('radio', { name: 'Changes +1234 −567' });
    expect(control.closest('.min-w-max')).toBeNull();
    expect(
      control.parentElement
        ?.querySelector('.invisible')
        ?.parentElement?.classList.contains('min-w-max')
    ).toBe(true);
    fireEvent.click(control);
    expect(value()).toBe('changes');
    setTotals('+25 −2');
    expect(
      screen.getByRole('radio', { name: 'Changes +25 −2', checked: true })
    ).toBeTruthy();
  }
);
