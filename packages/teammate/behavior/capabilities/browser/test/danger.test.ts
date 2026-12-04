import { expect, test } from 'bun:test';
import { type Control, dangerOf } from '../danger.ts';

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
