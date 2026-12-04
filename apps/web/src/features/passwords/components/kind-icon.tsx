import AmericanExpressIcon from '@icon/card-americanexpress.svg';
import DinersClubIcon from '@icon/card-dinersclub.svg';
import DiscoverIcon from '@icon/card-discover.svg';
import JcbIcon from '@icon/card-jcb.svg';
import MastercardIcon from '@icon/card-mastercard.svg';
import VisaIcon from '@icon/card-visa.svg';
import CodeIcon from '@icon/system/regular/code.svg';
import CreditCardIcon from '@icon/system/regular/credit-card.svg';
import GlobeIcon from '@icon/system/regular/globe.svg';
import NoteIcon from '@icon/system/regular/note.svg';
import ShieldCheckIcon from '@icon/system/regular/shield-check.svg';
import UserIcon from '@icon/system/regular/user.svg';
import type { Component } from 'solid-js';
import type { PasswordCardBrand, PasswordKind } from '../core/types';

export const KIND_ICONS: Record<PasswordKind, Component<{ class?: string }>> = {
  login: GlobeIcon,
  card: CreditCardIcon,
  note: NoteIcon,
  identity: UserIcon,
  api: CodeIcon,
  verification_code: ShieldCheckIcon,
};

/** Card network marks; a network without one shows like a card without a brand. */
export const CARD_BRAND_ICONS: Record<
  PasswordCardBrand,
  Component<{ class?: string }> | null
> = {
  visa: VisaIcon,
  mastercard: MastercardIcon,
  american_express: AmericanExpressIcon,
  discover: DiscoverIcon,
  diners_club: DinersClubIcon,
  jcb: JcbIcon,
  union_pay: null,
  maestro: null,
  mir: null,
  other: null,
};
