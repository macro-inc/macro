import { cleanup, render } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { CrmDefaultViewLoader } from './default-view';

const fixture = vi.hoisted(() => ({
  accessState: (): 'pending' | 'allowed' | 'denied' | 'error' => 'allowed',
  applied: vi.fn(),
}));

vi.mock('@app/observability/flow', () => ({ usePending: () => {} }));
vi.mock('../context/crm-context', () => ({
  useCrmContext: () => ({ accessState: () => fixture.accessState() }),
}));
vi.mock('./apply-view', () => ({
  useApplyCrmView: () => fixture.applied,
}));
vi.mock('./use-crm', () => ({
  usePersonalCrmViews: () => ({
    isLoading: () => false,
    defaultView: () => ({ config: { kind: 'crm', activeTab: 'people' } }),
  }),
  useTeamCrmViews: () => ({
    isLoading: () => false,
    defaultView: () => undefined,
  }),
}));

afterEach(() => {
  cleanup();
  fixture.accessState = () => 'allowed';
  fixture.applied.mockReset();
});

it('applies the default saved view on a fresh Customers entry', () => {
  render(() => (
    <CrmDefaultViewLoader withReplaceHistory={(apply) => apply()} />
  ));
  expect(fixture.applied).toHaveBeenCalledExactlyOnceWith({
    kind: 'crm',
    activeTab: 'people',
  });
});

it('leaves a member without CRM access on the pipeline Customers opened', () => {
  fixture.accessState = () => 'denied';
  render(() => (
    <CrmDefaultViewLoader withReplaceHistory={(apply) => apply()} />
  ));
  expect(fixture.applied).not.toHaveBeenCalled();
});

it.each([
  ['allowed', 1],
  ['denied', 0],
] as const)(
  'waits for the access proof before applying the default saved view (%s)',
  (proven, applies) => {
    const [state, setState] = createSignal<
      'pending' | 'allowed' | 'denied' | 'error'
    >('pending');
    fixture.accessState = state;
    render(() => (
      <CrmDefaultViewLoader withReplaceHistory={(apply) => apply()} />
    ));
    expect(fixture.applied).not.toHaveBeenCalled();
    setState(proven);
    expect(fixture.applied).toHaveBeenCalledTimes(applies);
  }
);
