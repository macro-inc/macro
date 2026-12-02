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
