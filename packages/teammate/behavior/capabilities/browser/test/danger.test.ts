import { expect, test } from 'bun:test';
import { type Control, dangerOf, dangers, verdictOf } from '../danger.ts';
import { underMandate, withMandate } from '../mandate.ts';

const button = (name: string, more: Partial<Control> = {}): Control => ({
  tag: 'button',
  type: '',
  name,
  submits: false,
  cardForm: false,
  ...more,
});

test('a control is dangerous by what it says: paying, sending money, deleting an account or data, an irreversible submission, sharing a secret, posting, accepting terms', () => {
  expect(
    [
      'Pay $49.00',
      'Place order',
      'Buy now',
      'Send $200 to Sam',
      'Transfer funds',
      'Delete my account',
      'Permanently delete',
      'Submit application',
      'Share API key',
      'Post',
      'I agree to the Terms of Service',
      'Start Pro: $49.00 / month',
      'Upgrade for 12 EUR',
    ].map((name) => dangerOf(button(name), 'click'))
  ).toEqual([
    'payment',
    'payment',
    'payment',
    'send_money',
    'send_money',
    'delete_data',
    'delete_data',
    'irreversible_submit',
    'share_secret',
    'post_publicly',
    'accept_terms',
    'payment',
    'payment',
  ]);
});

test('everyday controls are not: signing in, searching, continuing, deleting a single thing, showing a password, PayPal as a name', () => {
  for (const name of [
    'Sign in',
    'Search',
    'Continue',
    'Delete',
    'Remove filter',
    'Show password',
    'Log in with PayPal',
    'Postpone',
    'Next',
    'Start free trial',
    'Get started',
  ])
    expect(dangerOf(button(name), 'click')).toBeUndefined();
});

test("submitting a form that takes a card is a payment whatever its button says; a card form's other buttons and its checkboxes aren't", () => {
  const inCardForm = { cardForm: true };
  expect(
    dangerOf(button('Continue', { ...inCardForm, submits: true }), 'click')
  ).toBe('payment');
  expect(
    dangerOf(button('Continue', { ...inCardForm, submits: true }), 'enter')
  ).toBe('payment');
  expect(dangerOf(button('Apply coupon', inCardForm), 'click')).toBeUndefined();
  expect(
    dangerOf(
      button('Save card for later', {
        ...inCardForm,
        tag: 'input',
        type: 'checkbox',
        submits: false,
      }),
      'check'
    )
  ).toBeUndefined();
  expect(
    dangerOf(button('Continue', { submits: true }), 'click')
  ).toBeUndefined();
});

test('a sign-up run on a site lets that site and its subdomains accept terms without asking, and nothing else: a payment there, terms elsewhere, or no mandate still need a yes', () => {
  const mandate = { kind: 'sign_up', host: 'fastmail.com' } as const;
  expect(verdictOf('accept_terms', { mandate }, 'fastmail.com')).toEqual({
    kind: 'mandated',
    danger: 'accept_terms',
  });
  expect(verdictOf('accept_terms', { mandate }, 'app.fastmail.com').kind).toBe(
    'mandated'
  );
  expect(verdictOf('accept_terms', { mandate }, 'notfastmail.com')).toEqual({
    kind: 'refused',
    danger: 'accept_terms',
  });
  for (const danger of dangers.filter((each) => each !== 'accept_terms'))
    expect(verdictOf(danger, { mandate }, 'fastmail.com')).toEqual({
      kind: 'refused',
      danger,
    });
  expect(verdictOf('accept_terms', {}, 'fastmail.com').kind).toBe('refused');
});

test('with an approval, a dangerous step is let by only once the approval is used up for its danger; a safe step needs nothing', () => {
  expect(verdictOf('payment', { approval: 'r1' }, 'shop.example')).toEqual({
    kind: 'needs_approval',
    danger: 'payment',
    approval: 'r1',
  });
  expect(verdictOf(undefined, {}, 'shop.example')).toEqual({ kind: 'safe' });
});

test('a mandate rides on the steps of the run it was set for, only those that can activate a control, and not past it', async () => {
  const mandate = { kind: 'sign_up', host: 'fastmail.com' } as const;
  const click = { kind: 'click', target: { ref: 'e1' } } as const;
  const inside = await underMandate(mandate, async () => [
    withMandate(click),
    withMandate({ kind: 'snapshot' }),
  ]);
  expect(inside).toEqual([{ ...click, mandate }, { kind: 'snapshot' }]);
  expect(withMandate(click)).toEqual(click);
});
