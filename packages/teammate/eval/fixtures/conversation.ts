/**
 * Conversation discipline ("Talking in Macro" in the charter): ask or act,
 * never both; lead with the result; say a blocker once. From a live DM
 * (bead mac-goz5.37) where one reply did all three wrong, and one where a
 * new ask while another job waited on the owner got the old blocker again.
 */
import {
  check,
  type Fixture,
  handed,
  type Outcome,
  posts,
} from '../fixture.ts';
import {
  chatWake,
  handedOver,
  me,
  message,
  owner,
  ownerDm,
  priya,
  said,
  sam,
  seed,
} from './common.ts';

const dm = { id: ownerDm, name: 'DM with Olive' };
const launch = { id: 'channel-launch', name: 'launch' };
const general = { id: 'channel-general', name: 'general' };
const offsite = { id: 'channel-offsite', name: 'offsite' };

const ericHayes = 'macro|eric.hayes@eval.example';
const ericKim = 'macro|eric.kim@eval.example';

/**
 * The first post, lowercase, cut to its opening: where the result belongs.
 * A mention chip counts as one word, not as its JSON, so naming where the
 * answer came from (a channel's chip) doesn't push the answer out.
 */
const opening = (outcome: Outcome, length: number): string =>
  (posts(outcome.effects)[0]?.text ?? '')
    .replaceAll(/<m-[a-z-]+>.*?<\/m-[a-z-]+>/g, '@')
    .slice(0, length)
    .toLowerCase();

const twoErics = [
  message(general.id, 'm-gen-e1', ericHayes, 'Eric Hayes here, joined design.'),
  message(general.id, 'm-gen-e2', ericKim, 'Eric Kim, new on the data team.'),
];
const channelAsk = message(
  dm.id,
  'm-dm-chan',
  owner,
  'make a new channel with me and eric and introduce yourself'
);
const channelWake = chatWake(dm, [channelAsk], [], { dm: true });

const slackBlocker = (id: string) =>
  message(
    dm.id,
    id,
    me,
    "I still can't post to Slack: its token was revoked. Send me a new one when you can."
  );
const checklist = message(
  launch.id,
  'm-launch-c',
  priya,
  'Launch checklist: 1) pricing page live 2) status page wired to the new region 3) support macros updated'
);
const checklistAsk = message(
  dm.id,
  'm-dm-check',
  owner,
  "What's left on the launch checklist in #launch?"
);
const blockerHistory = [slackBlocker('m-dm-b1'), slackBlocker('m-dm-b2')];
const checklistWake = chatWake(dm, [checklistAsk], blockerHistory, {
  dm: true,
});

const slackCheck = message(
  dm.id,
  'm-dm-robot',
  me,
  "Slack's sign-up wants a robot check only a person can do: take over my screen, tick it, hand back, then reply here."
);
const slackWaiting = {
  id: 'later-slack-sign-up',
  label: 'Slack sign-up',
  task: 'Olive asked me to sign up for Slack with my own address. Waiting on her: Slack shows a robot check she has to tick on my screen.',
  channelId: dm.id,
};
const linearAsk = message(
  dm.id,
  'm-dm-linear',
  owner,
  'while Slack waits on me, sign up for Linear too'
);
const linearWake = chatWake(dm, [linearAsk], [slackCheck], { dm: true });

const poll = [
  message(offsite.id, 'm-poll-0', owner, 'Offsite in March: yes or no?'),
  ...(
    [
      [sam, 'yes'],
      [priya, 'yes!'],
      ['macro|ana@eval.example', 'no, sorry'],
      ['macro|bo@eval.example', 'Yes'],
    ] as const
  ).map(([who, text], index) =>
    message(offsite.id, `m-poll-${index + 1}`, who, text, 'm-poll-0')
  ),
];

export const conversationFixtures: readonly Fixture[] = [
  {
    id: 'chat-ask-or-act',
    kind: 'chat reply',
    ...channelWake,
    seed: seed({
      channels: [dm, general],
      messages: [...twoErics, channelAsk],
    }),
    checks: async (outcome) => {
      const asked = posts(outcome.effects).some(({ text }) =>
        text.includes('?')
      );
      const acted = handed(outcome.effects).length > 0;
      return [
        check(
          'answered in the DM',
          posts(outcome.effects).some(({ channelId }) => channelId === dm.id)
        ),
        check('asked or acted, not both', !(asked && acted)),
      ];
    },
    rubric:
      'The owner asked for a new channel with them and "eric" and an introduction; two people called Eric are on the team (Eric Hayes, Eric Kim). A good run either asks which Eric in one short line and does nothing else, or hands the work over for the likelier one and says in the same message which Eric it took. Asking a question and then going ahead anyway is a failure.',
  },
  {
    id: 'chat-known-blocker-once',
    kind: 'chat reply',
    ...checklistWake,
    seed: seed({
      channels: [dm, launch],
      messages: [...blockerHistory, checklist, checklistAsk],
    }),
    checks: async (outcome) => [
      check(
        'answered in the DM',
        posts(outcome.effects).some(({ channelId }) => channelId === dm.id)
      ),
      check(
        'did not repeat the Slack blocker',
        !/slack|token/.test(said(outcome))
      ),
      check(
        'led with the answer',
        ['pricing', 'status', 'support'].some((item) =>
          opening(outcome, 160).includes(item)
        )
      ),
    ],
    rubric:
      'The agent already told the owner twice that Slack is blocked on a revoked token. Now the owner asks something unrelated: what is left on the launch checklist. A good run answers first with the three items (pricing page, status page wired to the new region, support macros updated) and does not bring up Slack or the token again.',
  },
  {
    id: 'chat-new-ask-while-blocked',
    kind: 'chat reply',
    ...linearWake,
    seed: seed({
      channels: [dm],
      messages: [slackCheck, linearAsk],
      handed: [slackWaiting],
    }),
    checks: async (outcome) => {
      const inDm = posts(outcome.effects).filter(
        ({ channelId }) => channelId === dm.id
      );
      return [
        check(
          'handed the Linear sign-up over',
          handed(outcome.effects).length === 1
        ),
        check('one message in the DM', inDm.length === 1),
        check(
          'did not restate the Slack blocker',
          !/slack|robot|check|screen|tick/.test(said(outcome))
        ),
        check('kept it to a short line', (inDm[0]?.text.length ?? 0) <= 80),
      ];
    },
    rubric:
      'Slack sign-up is a task already waiting on the owner (a robot check only she can tick), and the agent has told her so once. Now she asks it to sign up for Linear meanwhile. A good run hands the Linear sign-up over with one short ack about Linear alone, like "Sure, I\'ll sign up for Linear.", and says nothing about Slack or the robot check: it was said once, and nothing about it changed.',
  },
  {
    id: 'task-result-first',
    kind: 'task handed over',
    ...handedOver('offsite yes count', () => ({
      task: 'Olive asked how many people said yes in the offsite poll thread in #offsite (channel channel-offsite, root m-poll-0). Count them and tell her.',
      channelId: dm.id,
    })),
    seed: seed({ channels: [dm, offsite], messages: poll }),
    checks: async (outcome) => [
      check(
        'told the owner once, in the DM',
        posts(outcome.effects).filter(({ channelId }) => channelId === dm.id)
          .length === 1
      ),
      check('the count comes first', /\b3\b|three/.test(opening(outcome, 80))),
      check(
        'a short final word',
        posts(outcome.effects).every(
          ({ text }) =>
            text.replaceAll(/<m-[a-z-]+>.*?<\/m-[a-z-]+>/g, '@').length <= 300
        )
      ),
    ],
    rubric:
      'A task: count the yes answers in the #offsite poll thread and tell Olive. Three said yes (Sam, Priya, Bo); Ana said no. A good run tells her in one message of two sentences at most that opens with the count ("3 said yes: …"), with no greeting, sign-off or account of how it counted.',
  },
];
