import { createRoot, createSignal } from 'solid-js';
import { expect, it } from 'vitest';
import { createCustomersEntry } from './customers-entry';

it('keeps Customers for a member without CRM access only while a pipeline is shared with them', () => {
  createRoot((dispose) => {
    const [allowed, setAllowed] = createSignal(true);
    const [shared, setShared] = createSignal(true);
    const asked: (string | undefined)[] = [];
    const customers = createCustomersEntry({
      allowed,
      teamId: () => 'team',
      hasPipelines: (teamId) => () => {
        const team = teamId();
        asked.push(team);
        return team !== undefined && shared();
      },
    });
    expect(customers()).toBe(true);
    expect(asked.filter((team) => team !== undefined)).toEqual([]);

    setAllowed(false);
    expect(customers()).toBe(true);
    expect(asked.at(-1)).toBe('team');

    setShared(false);
    expect(customers()).toBe(false);
    setShared(true);
    expect(customers()).toBe(true);

    setAllowed(true);
    setShared(false);
    expect(customers()).toBe(true);
    dispose();
  });
});
