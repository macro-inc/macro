import { cleanup, render } from '@solidjs/testing-library';
import { afterEach, expect, it, vi } from 'vitest';
import { CrmDefaultViewLoader } from './default-view';

const fixture = vi.hoisted(() => ({
  accessState: 'allowed' as 'pending' | 'allowed' | 'denied' | 'error',
  applied: vi.fn(),
}));

vi.mock('@app/observability/flow', () => ({ usePending: () => {} }));
vi.mock('../context/crm-context', () => ({
  useCrmContext: () => ({ accessState: () => fixture.accessState }),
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
  fixture.accessState = 'allowed';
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
  fixture.accessState = 'denied';
  render(() => (
    <CrmDefaultViewLoader withReplaceHistory={(apply) => apply()} />
  ));
  expect(fixture.applied).not.toHaveBeenCalled();
});
