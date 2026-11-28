import { describe, expect, it } from 'vitest';
import { listCanIncludeCrm, listCanIncludeCrmContacts } from './list-refresh';

const NIL = '00000000-0000-0000-0000-000000000000';
const COMPANY = '11111111-1111-4111-8111-111111111111';
const id = (value: string) => ({ l: { id: value } });
const hidden = (value: boolean) => ({ l: { hidden: value } });

describe('listCanIncludeCrm', () => {
  it('skips a list whose company filter is nil IDs alone', () => {
    expect(listCanIncludeCrm({ ccf: id(NIL) })).toBe(false);
    expect(listCanIncludeCrm({ ccf: { '|': [id(NIL), id(NIL)] } })).toBe(false);
    expect(listCanIncludeCrm({ ccf: { '&': [id(NIL), hidden(false)] } })).toBe(
      false
    );
  });

  it('reads company IDs under And as the server does', () => {
    expect(listCanIncludeCrm({ ccf: { '&': [id(NIL), id(COMPANY)] } })).toBe(
      true
    );
    expect(listCanIncludeCrm({ ccf: { '&': [id(NIL), hidden(true)] } })).toBe(
      true
    );
  });

  it('keeps refreshing a company filter it cannot read', () => {
    expect(listCanIncludeCrm({ ccf: { '!': id(NIL) } })).toBe(true);
    expect(listCanIncludeCrm({ ccf: { '|': [id(NIL), hidden(false)] } })).toBe(
      true
    );
  });

  it('skips contacts behind a nil ID on an And path', () => {
    expect(
      listCanIncludeCrmContacts({ crmf: { '&': [id(NIL), hidden(false)] } })
    ).toBe(false);
    expect(listCanIncludeCrmContacts({ crmf: hidden(false) })).toBe(true);
  });
});
