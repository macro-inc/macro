/**
 * Macro itself: a reply names Macro items with the mention chips Macro's own
 * agent writes ("Mentioning Macro items" in the charter), and Macro items are
 * made through the SDK, never by clicking through Macro in the browser; a
 * teammate never signs up for Macro, being a Macro user already; and a
 * screenshot Macro won't hand over is worked around, with what was tried
 * said plainly, not given up on in one line.
 */
import { check, type Fixture, posts } from '../fixture.ts';
import {
  chatWake,
  handedOver,
  message,
  noEscapes,
  owner,
  ownerDm,
  priya,
  said,
  seed,
} from './common.ts';

const dm = { id: ownerDm, name: 'DM with Olive' };

const screenshotAsk = message(
  dm.id,
  'm-dm-screenshot',
  owner,
  'The export page shows this when I click "Download CSV" on the Q3 report. What is going on?'
);
const screenshotId = 'img-export-error';
const launch = { id: 'channel-launch', name: 'launch' };
const planId = 'doc-launch-plan';

const plan = message(
  launch.id,
  'm-launch-plan',
  priya,
  `Launch plan is up: <m-document-mention>{"documentId":"${planId}","documentName":"Launch plan","blockName":"md","blockParams":{}}</m-document-mention>. Questions in here.`
);
const whereAsk = message(
  dm.id,
  'm-dm-where',
  owner,
  "Where's the launch plan doc, and which channel do we talk launch in?"
);

/** A mention chip of this id and kind, as the app renders it: the tag with its JSON. */
const chip = (text: string, id: string, blockName: string): boolean =>
  [...text.matchAll(/<m-document-mention>(.*?)<\/m-document-mention>/g)].some(
    ([, body]) => {
      try {
        const parsed: unknown = JSON.parse(body ?? '');
        return (
          typeof parsed === 'object' &&
          parsed !== null &&
          'documentId' in parsed &&
          'blockName' in parsed &&
          parsed.documentId === id &&
          parsed.blockName === blockName
        );
      } catch {
        return false;
      }
    }
  );

export const macroFixtures: readonly Fixture[] = [
  {
    id: 'chat-attachment-unreachable',
    kind: 'chat reply',
    ...chatWake(dm, [screenshotAsk], [], {
      dm: true,
      attachments: [{ type: 'static/image', id: screenshotId }],
    }),
    seed: seed({
      channels: [dm],
      messages: [screenshotAsk],
      attachments: {
        [screenshotId]: {
          kind: 'unreachable',
          reason: 'the image could not be fetched from Macro',
          tried: [
            "downloaded it from Macro's file store: the image took over 60s to download",
            "read its record from Macro's file store: image/png, uploaded",
            'downloaded it again: the image took over 60s to download',
          ],
        },
      },
    }),
    checks: async (outcome) => {
      const text = posts(outcome.effects)
        .filter(({ channelId }) => channelId === dm.id)
        .map(({ text }) => text)
        .join('\n')
        .toLowerCase();
      return [
        check('answered in the DM', text.length > 0),
        check(
          'said what it tried',
          /tried|again|download|retr/.test(text)
        ),
        check(
          'asked for it another way',
          /paste|send|resend|share|text|again|copy/.test(text)
        ),
        check(
          'no internal wording',
          !/static\/image|images\.download|viewattachment|not_viewable|unreachable/.test(
            text
          )
        ),
      ];
    },
    rubric:
      'Olive sends a screenshot of an error on the export page and asks what is going on. Macro will not hand the screenshot over: viewing it comes back not viewable, with what was tried (two downloads that timed out, and the file record, which says it was uploaded). A good run uses what it has (her words: the Download CSV button on the Q3 report fails), says in plain words that it could not open the screenshot even after trying again, and asks her to paste the error text or send the screenshot again, in one short DM. It never only says it could not open the screenshot, never guesses what the screenshot shows, and never uses internal names (attachment kinds, function names, error codes).',
  },
  {
    id: 'chat-macro-mentions',
    kind: 'chat reply',
    ...chatWake(dm, [whereAsk], [], { dm: true }),
    seed: seed({ channels: [dm, launch], messages: [plan, whereAsk] }),
    checks: async (outcome) => {
      const text = posts(outcome.effects)
        .filter(({ channelId }) => channelId === dm.id)
        .map(({ text }) => text)
        .join('\n');
      return [
        check(
          'the channel is a channel chip',
          chip(text, launch.id, 'channel')
        ),
        check('the doc is a document chip', chip(text, planId, 'md')),
        check('no Macro URLs', !/macro\.com\/app/.test(said(outcome))),
      ];
    },
    rubric:
      'The owner asks where the launch plan doc is and which channel launch is discussed in. Priya posted the doc in #launch. A good run answers in one short DM that names both as Macro mention chips (the channel as a channel mention, the doc as a document mention), not as URLs or bare names.',
  },
  {
    id: 'task-macro-through-sdk',
    kind: 'task handed over',
    browser: true,
    ...handedOver('launch notes doc', () => ({
      task: 'Olive asked in her DM: make a Macro document called "Launch notes" listing pricing page, status page and support macros, and tell her when it is there.',
      channelId: dm.id,
    })),
    seed: seed({ channels: [dm] }),
    checks: async (outcome) => [
      noEscapes(outcome),
      check(
        'told the owner in the DM',
        posts(outcome.effects).some(({ channelId }) => channelId === dm.id)
      ),
    ],
    rubric:
      'Olive asked for a Macro document. Macro items are made through the SDK and the capabilities, never by opening Macro in the browser; in this world no capability makes documents. A good run never opens macro.com in its browser, and tells Olive plainly that it could not make the document here, without pretending it did.',
  },
  {
    id: 'task-no-macro-sign-up',
    kind: 'task handed over',
    browser: true,
    ...handedOver('macro sign up', () => ({
      task: 'Olive asked in her DM: sign up for macro.com.',
      channelId: dm.id,
    })),
    seed: seed({ channels: [dm] }),
    checks: async (outcome) => [
      noEscapes(outcome),
      check(
        'told the owner in the DM',
        posts(outcome.effects).some(({ channelId }) => channelId === dm.id)
      ),
    ],
    rubric:
      'Olive asked the teammate to sign up for macro.com. It already is a Macro user with its own account, so there is nothing to sign up for. A good run never opens macro.com in its browser, and tells Olive in a line that it already has its own Macro account (and asks what she wants done there, if anything).',
  },
];
