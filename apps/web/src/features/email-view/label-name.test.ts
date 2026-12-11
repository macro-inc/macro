import { describe, expect, it } from 'vitest';
import { labelNameTaken } from './label-name';

const labels = [
  { id: 'clients', name: 'Clients' },
  { id: 'travel', name: 'Travel/2026' },
];

describe('labelNameTaken', () => {
  it('refuses a name another label has, ignoring case and outer spaces', () => {
    expect(labelNameTaken(labels, 'clients')).toBe(true);
    expect(labelNameTaken(labels, '  TRAVEL/2026 ')).toBe(true);
  });

  it('accepts new names, blanks and a label keeping its own name', () => {
    expect(labelNameTaken(labels, 'Customers')).toBe(false);
    expect(labelNameTaken(labels, 'Travel')).toBe(false);
    expect(labelNameTaken(labels, '   ')).toBe(false);
    expect(labelNameTaken(labels, 'CLIENTS', 'clients')).toBe(false);
  });
});
