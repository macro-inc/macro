import { cleanup, render, screen } from '@solidjs/testing-library';
import { createSignal, type JSX, type ParentProps } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { CustomerContactPill } from './customer-contact-pill';

type AccessState = 'pending' | 'allowed' | 'denied' | 'error';
type TeamQuery = { isPending: boolean; data: unknown };
const state = vi.hoisted(() => ({
  access: (() => 'allowed') as () => string,
  signedIn: (() => true) as () => boolean,
  team: (() => ({ isPending: true, data: undefined })) as () => {
    isPending: boolean;
    data: unknown;
  },
}));
vi.mock('@service-storage/crm-access-authority', () => ({
  crmAccessAuthority: {
    allowed: () => state.access() === 'allowed',
    provenAllowed: () => state.access() === 'allowed',
    state: () => state.access(),
  },
  crmAccessAllowed: () => state.access() !== 'denied',
}));
vi.mock('@queries/team/teams', () => ({
  useCurrentTeamQuery: () => ({
    get isPending() {
      return state.team().isPending;
    },
    get data() {
      return state.team().data;
    },
  }),
}));
vi.mock('@core/context/user', () => ({
  useIsAuthenticated: () => () => state.signedIn(),
}));
vi.mock('@core/context/quickAccess', () => ({
  useQuickAccess: () => ({ useList: () => ({ items: () => [] }) }),
}));
vi.mock('@property', () => ({
  Property: {
    Root: (props: {
      children: (shown: () => object) => JSX.Element;
      property: object;
    }) => props.children(() => props.property),
    Tooltip: (props: ParentProps) => props.children,
    Pill: (props: ParentProps) => <button>{props.children}</button>,
    Text: () => 'Customer / Contact',
    Caret: () => null,
  },
}));

function teamQuery(crmEnabled: boolean): TeamQuery {
  return {
    isPending: false,
    data: { team: { id: 'team-1', crm_enabled: crmEnabled }, members: [] },
  };
}

function renderPill() {
  render(() => (
    <CustomerContactPill
      values={{}}
      onChange={() => {}}
      editor={() => <div>Customer picker</div>}
    />
  ));
}

const pill = () => screen.queryByRole('button', { name: 'Customer / Contact' });

beforeEach(() => {
  state.access = () => 'allowed';
  state.signedIn = () => true;
  state.team = () => teamQuery(true);
});
afterEach(cleanup);

it('shows the customer picker to a member of a team with CRM whose access is proven', () => {
  renderPill();

  expect(pill()).toBeTruthy();
});

it.each([
  {
    viewer: 'a person in no team',
    setup: () => {
      state.team = () => ({ isPending: false, data: null });
    },
  },
  {
    viewer: 'a member of a team without CRM',
    setup: () => {
      state.team = () => teamQuery(false);
    },
  },
  {
    viewer: 'a member whose CRM access is still being checked',
    setup: () => {
      state.access = () => 'pending';
    },
  },
  {
    viewer: 'a member whose CRM access check failed',
    setup: () => {
      state.access = () => 'error';
    },
  },
  {
    viewer: 'a signed-out viewer',
    setup: () => {
      state.signedIn = () => false;
    },
  },
  {
    viewer: 'a member whose team is still loading',
    setup: () => {
      state.team = () => ({ isPending: true, data: undefined });
    },
  },
])('conceals the customer picker from $viewer', ({ setup }) => {
  setup();
  renderPill();

  expect(pill()).toBeNull();
  expect(screen.queryByText('Customer picker')).toBeNull();
});

it('shows the customer picker once access is proven and unmounts it on revocation', () => {
  const [access, setAccess] = createSignal<AccessState>('pending');
  state.access = access;
  renderPill();
  expect(pill()).toBeNull();

  setAccess('allowed');
  expect(pill()).toBeTruthy();

  setAccess('denied');
  expect(pill()).toBeNull();
  expect(screen.queryByText('Customer picker')).toBeNull();
});
