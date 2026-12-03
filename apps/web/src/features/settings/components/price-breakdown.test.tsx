import type { SubscriptionBilling } from '@service-auth/generated/schemas';
import { cleanup, render, screen } from '@solidjs/testing-library';
import { afterEach, expect, it } from 'vitest';
import { PriceBreakdown } from './price-breakdown';
import { TeamBillingBreakdown } from './team-billing-breakdown';

afterEach(cleanup);

it('shows provider charges as they are, with the next invoice beside them', () => {
  const billing: SubscriptionBilling = {
    currency: 'usd',
    interval: 'month',
    humanSeats: { quantity: 1, amount: 2000 },
    subscriptionTotal: 5000,
    nextInvoice: { amount: 5345, date: '2026-12-05' },
    lineItems: [
      {
        kind: 'other',
        name: 'Macro computer (billed before computers were free)',
        quantity: 1,
        unitAmount: 3000,
        amount: 3000,
      },
    ],
  };
  render(() => <TeamBillingBreakdown billing={billing} />);
  expect(
    screen.getByText('Macro computer (billed before computers were free)')
  ).toBeTruthy();
  expect(screen.getByText('$30.00')).toBeTruthy();
  expect(screen.getByText('$50.00')).toBeTruthy();
  expect(screen.getByText('$53.45')).toBeTruthy();
});

it('totals its rows and says how the invoice may differ', () => {
  render(() => (
    <PriceBreakdown
      items={[{ name: 'Human seat', description: '1 paid seat', amount: 2000 }]}
      currency="usd"
      interval="month"
      total={2000}
      note="Invoices may differ."
    />
  ));
  expect(screen.getAllByText('$20.00')).toHaveLength(2);
  expect(screen.getByText('Invoices may differ.')).toBeTruthy();
});
