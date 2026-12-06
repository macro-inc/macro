import { t } from '@app/lib/i18n';
import { match } from 'ts-pattern';
import {
  type Feeling,
  type FeelingBand,
  feelingBand,
  type PeopleAct,
  type PeopleChannel,
  type PeopleDimension,
  type PeopleStatus,
} from '../core/people';

export function statusLabel(status: PeopleStatus): string {
  return match(status)
    .with('close', () => t('teammatePeople.statusClose'))
    .with('friendly', () => t('teammatePeople.statusFriendly'))
    .with('justMet', () => t('teammatePeople.statusJustMet'))
    .with('neutral', () => t('teammatePeople.statusNeutral'))
    .with('wary', () => t('teammatePeople.statusWary'))
    .with('thinIce', () => t('teammatePeople.statusThinIce'))
    .exhaustive();
}

export function dimensionLabel(dimension: PeopleDimension): string {
  return match(dimension)
    .with('like', () => t('teammatePeople.like'))
    .with('trust', () => t('teammatePeople.trust'))
    .with('respect', () => t('teammatePeople.respect'))
    .exhaustive();
}

export function channelLabel(channel: PeopleChannel): string {
  return match(channel)
    .with('chat', () => t('teammatePeople.channelChat'))
    .with('call', () => t('teammatePeople.channelCall'))
    .with('mail', () => t('teammatePeople.channelMail'))
    .exhaustive();
}

export function actLabel(act: PeopleAct, agentName: string): string {
  return match(act)
    .with('helped', () => t('teammatePeople.actHelped'))
    .with('kept_word', () => t('teammatePeople.actKeptWord'))
    .with('good_work', () => t('teammatePeople.actGoodWork'))
    .with('straight_talk', () => t('teammatePeople.actStraightTalk'))
    .with('kind', () => t('teammatePeople.actKind'))
    .with('broke_word', () => t('teammatePeople.actBrokeWord'))
    .with('false_claim', () => t('teammatePeople.actFalseClaim'))
    .with('undermined', () => t('teammatePeople.actUndermined'))
    .with('pushed_past_no', () => t('teammatePeople.actPushedPastNo'))
    .with('contempt', () => t('teammatePeople.actContempt'))
    .with('flattery', () => t('teammatePeople.actFlattery'))
    .with('told_how_to_feel', () =>
      t('teammatePeople.actToldHowToFeel', { name: agentName })
    )
    .with('gossip', () => t('teammatePeople.actGossip'))
    .with('bluster', () => t('teammatePeople.actBluster'))
    .with('other', () => t('teammatePeople.actOther'))
    .exhaustive();
}

function likeWords(band: FeelingBand): string {
  return match(band)
    .with('high', () => t('teammatePeople.likeHigh'))
    .with('up', () => t('teammatePeople.likeUp'))
    .with('down', () => t('teammatePeople.likeDown'))
    .with('low', () => t('teammatePeople.likeLow'))
    .exhaustive();
}

function trustWords(band: FeelingBand): string {
  return match(band)
    .with('high', () => t('teammatePeople.trustHigh'))
    .with('up', () => t('teammatePeople.trustUp'))
    .with('down', () => t('teammatePeople.trustDown'))
    .with('low', () => t('teammatePeople.trustLow'))
    .exhaustive();
}

function respectWords(band: FeelingBand): string {
  return match(band)
    .with('high', () => t('teammatePeople.respectHigh'))
    .with('up', () => t('teammatePeople.respectUp'))
    .with('down', () => t('teammatePeople.respectDown'))
    .with('low', () => t('teammatePeople.respectLow'))
    .exhaustive();
}

/**
 * The feeling as the agent reads it: a sentence per dimension that says
 * something, or one line when none does.
 */
export function feelingWords(feeling: Feeling, known: boolean): string[] {
  if (!known) return [t('teammatePeople.feelingUnknown')];
  const like = feelingBand(feeling.like);
  const trust = feelingBand(feeling.trust);
  const respect = feelingBand(feeling.respect);
  const words = [
    like && likeWords(like),
    trust && trustWords(trust),
    respect && respectWords(respect),
  ].filter((part): part is string => Boolean(part));
  return words.length > 0 ? words : [t('teammatePeople.feelingNone')];
}
