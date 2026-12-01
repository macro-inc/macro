import type { PurchaseSizeOffer } from '@service-auth/computers';
import type { CardBrand } from '@service-auth/generated/schemas';
import { match } from 'ts-pattern';

/**
 * The computer an agent gets: the first size on sale. Agents have one
 * computer and no size to pick; the server will offer only that one.
 */
export function agentComputerOffer<Offer extends PurchaseSizeOffer>(
  offers: readonly Offer[] | undefined
): Offer | undefined {
  return offers?.find((offer) => !offer.soldOut);
}

/**
 * What an agent's computer costs per minute while it is awake, in US cents.
 * Pay-as-it-works billing (v1): the computer sleeps while the agent waits.
 */
export const COMPUTER_CENTS_PER_AWAKE_MINUTE = 0.35;

/** "$0.0035", in the interface's number format. */
export function formatPerMinute(cents: number, locale: string): string {
  return new Intl.NumberFormat(locale, {
    style: 'currency',
    currency: 'USD',
    minimumFractionDigits: 2,
    maximumFractionDigits: 4,
  }).format(cents / 100);
}

/** A card network as people name it; `undefined` for one we can't name. */
export function cardBrandName(brand: CardBrand): string | undefined {
  return match(brand)
    .returnType<string | undefined>()
    .with('visa', () => 'Visa')
    .with('mastercard', () => 'Mastercard')
    .with('amex', () => 'American Express')
    .with('discover', () => 'Discover')
    .with('diners', () => 'Diners Club')
    .with('jcb', () => 'JCB')
    .with('unionpay', () => 'UnionPay')
    .with('eftpos_au', () => 'eftpos')
    .with('unknown', () => undefined)
    .exhaustive(() => undefined);
}
