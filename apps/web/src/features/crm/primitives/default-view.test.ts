import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import type { CrmViewConfig } from '../core/saved-view';
import { createDefaultCrmView } from './default-view';

const config: CrmViewConfig = {
  kind: 'crm',
  searchText: 'Acme',
};

describe('default CRM view', () => {
  it('waits for both sources, prefers personal, and never reapplies on refetch', () => {
    const apply = vi.fn();
    const [loading, setLoading] = createSignal(true);
    const [personal, setPersonal] = createSignal<CrmViewConfig | undefined>();
    const dispose = createRoot((dispose) => {
      createDefaultCrmView({
        access: () => 'allowed',
        personalLoading: loading,
        teamLoading: () => false,
        personal,
        team: () => ({ kind: 'crm', searchText: 'team' }),
        apply,
      });
      return dispose;
    });
    expect(apply).not.toHaveBeenCalled();
    setPersonal(config);
    setLoading(false);
    expect(apply).toHaveBeenCalledExactlyOnceWith(config);
    setPersonal({ ...config, searchText: 'changed' });
    expect(apply).toHaveBeenCalledTimes(1);
    dispose();
  });
  it('falls back to the team default', () => {
    const apply = vi.fn();
    const dispose = createRoot((dispose) => {
      createDefaultCrmView({
        access: () => 'allowed',
        personalLoading: () => false,
        teamLoading: () => false,
        personal: () => undefined,
        team: () => config,
        apply,
      });
      return dispose;
    });
    expect(apply).toHaveBeenCalledExactlyOnceWith(config);
    dispose();
  });
  it.each([
    ['allowed', [config]],
    ['denied', []],
  ] as const)(
    'waits for the access proof, then applies only with CRM access (%s)',
    (proven, applied) => {
      const apply = vi.fn();
      const [access, setAccess] = createSignal<
        'pending' | 'allowed' | 'denied' | 'error'
      >('pending');
      const dispose = createRoot((dispose) => {
        createDefaultCrmView({
          access,
          personalLoading: () => false,
          teamLoading: () => false,
          personal: () => config,
          team: () => undefined,
          apply,
        });
        return dispose;
      });
      expect(apply).not.toHaveBeenCalled();
      setAccess(proven);
      expect(apply.mock.calls).toEqual(applied.map((view) => [view]));
      setAccess('allowed');
      expect(apply.mock.calls).toEqual(applied.map((view) => [view]));
      dispose();
    }
  );
});
