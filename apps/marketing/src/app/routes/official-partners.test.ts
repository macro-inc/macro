import { afterEach, describe, expect, it } from 'vitest';
import { readOfficialPartners } from './official-partners';

afterEach(() => {
  localStorage.clear();
  document.cookie = 'macro_official_partners=; Path=/; Max-Age=0';
});

describe('readOfficialPartners', () => {
  it('reads the partner database and leaves email out', () => {
    localStorage.setItem(
      'macro:partner-portal:v1',
      JSON.stringify({
        partners: [
          {
            name: 'Ada Okonkwo',
            email: 'ada@northwind.example',
            organization: 'Northwind Studio',
            status: 'accepted',
          },
        ],
      })
    );
    expect(readOfficialPartners()).toEqual([
      {
        name: 'Ada Okonkwo',
        organization: 'Northwind Studio',
        status: 'accepted',
      },
    ]);
    expect(JSON.stringify(readOfficialPartners())).not.toContain('@');
  });

  it('uses the cookie when this origin has no database', () => {
    document.cookie = `macro_official_partners=${encodeURIComponent(
      JSON.stringify([
        { name: 'Sam Herrera', organization: 'Harbor & Co', status: 'applied' },
      ])
    )}; Path=/`;
    expect(readOfficialPartners()).toEqual([
      { name: 'Sam Herrera', organization: 'Harbor & Co', status: 'applied' },
    ]);
  });

  it('returns null when nothing is stored', () => {
    expect(readOfficialPartners()).toBeNull();
  });
});
