import { formatLocale, t } from '@app/lib/i18n';
import type { SubscriptionBilling } from '@service-auth/generated/schemas';
import { Show } from 'solid-js';
import { formatBillingAmount } from '../core/format-billing-amount';
import { SettingsCard, SettingsRow, SettingsSection } from '../primitives';
import { PriceBreakdown, type PriceBreakdownItem } from './price-breakdown';

/** Current subscription amounts, never an estimate from catalog prices. */
export function TeamBillingBreakdown(props: { billing: SubscriptionBilling }) {
  const money = (amount: number) =>
    formatBillingAmount(amount, props.billing.currency, formatLocale());
  const interval = () =>
    t(
      props.billing.interval === 'month'
        ? 'settingsBilling.month'
        : 'settingsBilling.year'
    );
  const otherLines = () =>
    props.billing.lineItems.filter((line) => line.kind === 'other');
  const items = (): PriceBreakdownItem[] => [
    {
      name: t('settingsBilling.humanSeats'),
      description: t('settingsBilling.paidSeats', {
        count: props.billing.humanSeats.quantity,
      }),
      amount: props.billing.humanSeats.amount,
    },
    ...otherLines().map((line) => ({
      name: line.name,
      description:
        line.unitAmount != null
          ? t('settingsBilling.unitPrice', {
              count: line.quantity,
              amount: money(line.unitAmount),
              interval: interval(),
            })
          : t('settingsBilling.items', { count: line.quantity }),
      amount: line.amount,
    })),
  ];
  const invoiceDate = () => {
    const value = props.billing.nextInvoice?.date;
    if (!value) return undefined;
    const date = new Date(value);
    return Number.isNaN(date.getTime())
      ? undefined
      : date.toLocaleDateString(formatLocale(), {
          month: 'long',
          day: 'numeric',
          year: 'numeric',
        });
  };
  return (
    <SettingsSection
      title={t('settingsBilling.breakdown')}
      description={t('settingsBilling.currentSubscription', {
        interval: interval(),
      })}
      target="subscription-breakdown"
    >
      <SettingsCard class="px-4">
        <PriceBreakdown
          items={items()}
          currency={props.billing.currency}
          interval={props.billing.interval}
          total={props.billing.subscriptionTotal}
          note={t('settingsBilling.invoiceNote')}
        />
        <SettingsRow
          class="grid! grid-cols-[minmax(0,1fr)_auto] px-0"
          label={t('settingsBilling.nextInvoice')}
          description={
            invoiceDate() ??
            t(
              props.billing.nextInvoice
                ? 'settingsBilling.dateUnavailable'
                : 'settingsBilling.noInvoice'
            )
          }
        >
          <Show when={props.billing.nextInvoice}>
            {(invoice) => (
              <span class="text-sm tabular-nums">
                {money(invoice().amount)}
              </span>
            )}
          </Show>
        </SettingsRow>
      </SettingsCard>
    </SettingsSection>
  );
}
