import { describe, expect, it } from 'vitest';
import {
  type SearchOperatorValues,
  searchNameBeingTyped,
  searchOperatorCompletions,
  searchOperatorTypedWhole,
} from './search-operator-completions';

const VALUES: SearchOperatorValues = {
  people: [{ email: 'ana@example.com', name: 'Ana Lima' }],
  tags: ['Finance', 'Team offsite', 'Travel'],
  inboxes: ['me@example.com', 'team@example.com'],
  ownInboxes: ['me@example.com'],
  channels: [
    { id: 'c1', name: 'launch' },
    { id: 'c2', name: 'Q3 launch' },
  ],
};

const inserts = (text: string) =>
  searchOperatorCompletions(text, VALUES).map((row) => row.insert);

describe('searchOperatorCompletions', () => {
  it('offers operator names for a word that starts one', () => {
    expect(inserts('launch ty')).toEqual(['type:']);
    expect(inserts('in')).toEqual(['inbox:', 'in:']);
    expect(inserts('launch t')).toEqual([]);
    expect(inserts('launch ')).toEqual([]);
  });

  it('offers the values an operator takes', () => {
    expect(inserts('type:ta')).toEqual(['type:task']);
    expect(inserts('status:in_')).toEqual([
      'status:in_progress',
      'status:in_review',
    ]);
    expect(inserts('priority:')).toEqual([
      'priority:urgent',
      'priority:high',
      'priority:medium',
      'priority:low',
    ]);
  });

  it('offers the agents an agent: being typed names, by their handle', () => {
    const values: SearchOperatorValues = {
      ...VALUES,
      agents: [
        { name: 'Bug Triage', handle: 'triage-bot' },
        { name: 'Code Review', handle: 'reviewer' },
      ],
    };
    const agents = (text: string) =>
      searchOperatorCompletions(text, values).map((row) => row.insert);
    expect(agents('agent:tri')).toEqual(['agent:@triage-bot']);
    expect(agents('agent:@rev')).toEqual(['agent:@reviewer']);
  });

  it('offers a kind by the other name it takes that is being typed', () => {
    expect(inserts('type:mee')).toEqual(['type:meeting']);
    expect(inserts('type:Ev')).toEqual(['type:event']);
    expect(inserts('type:e')).toEqual(['type:email', 'type:event']);
    expect(inserts('type:mai')).toEqual(['type:mail']);
    expect(inserts('type:m'), 'kinds before file types').toEqual([
      'type:mail',
      'type:meeting',
      'type:markdown',
    ]);
    expect(inserts('type:cal')).toEqual(['type:call', 'type:calendar']);
    expect(inserts('type:meetings')).toEqual([]);
    expect(searchOperatorTypedWhole('type:events', VALUES)).toBe(true);
    expect(searchOperatorTypedWhole('type:meet', VALUES)).toBe(false);
  });

  it('leaves out the kinds and file types the search already names', () => {
    expect(inserts('type:task OR type:meeting type:')).toEqual([
      'type:doc',
      'type:email',
      'type:channel',
      'type:call',
      'type:folder',
      'type:agent',
      'type:markdown',
      'type:canvas',
    ]);
    expect(
      inserts('type:meeting type:ca'),
      'the calendar, named as meetings'
    ).toEqual(['type:call', 'type:canvas']);
    expect(inserts('type:Events budget type:mee')).toEqual([]);
    expect(inserts('type:pdf type:p')).toEqual([]);
    expect(inserts('type:pdf type:')).toContain('type:doc');
    expect(
      searchOperatorTypedWhole('type:task type:task', VALUES),
      'a repeat typed whole is still whole'
    ).toBe(true);
  });

  it('leaves out the people and tags the search already names', () => {
    expect(inserts('from:me OR from:')).toEqual(['from:ana@example.com']);
    expect(inserts('budget from:ana@example.com from:')).toEqual(['from:me']);
    expect(inserts('assignee:me assignee:')).toEqual([
      'assignee:ana@example.com',
    ]);
    expect(
      inserts('author:"Ana@Example.com" author:'),
      'quoted, in any case'
    ).toEqual(['author:me']);
    expect(
      inserts('from:ana@example.com Ana'),
      'a name offers only the operator that lacks them'
    ).toEqual(['assignee:ana@example.com']);
    expect(inserts('tag:Finance OR tag:')).toEqual([
      'tag:"Team offsite"',
      'tag:Travel',
    ]);
    expect(inserts('tag:"team offsite" tag:T')).toEqual(['tag:Travel']);
    expect(
      searchOperatorTypedWhole('tag:Finance tag:Finance', VALUES),
      'a repeat typed whole is still whole'
    ).toBe(true);
  });

  it('counts me and the person’s own inboxes as one sender', () => {
    const own: SearchOperatorValues = {
      ...VALUES,
      people: [{ email: 'me@example.com', name: 'Me' }, ...VALUES.people],
    };
    const offered = (text: string) =>
      searchOperatorCompletions(text, own).map((row) => row.insert);
    expect(offered('from:me OR from:')).toEqual(['from:ana@example.com']);
    expect(offered('from:ME@example.com OR from:')).toEqual([
      'from:ana@example.com',
    ]);
    expect(offered('assignee:me assignee:'), 'senders only').toEqual([
      'assignee:me@example.com',
      'assignee:ana@example.com',
    ]);
  });

  // `from:me` reads only the inboxes the person owns, as the search service
  // does: mail in an inbox shared with them is the sharer's.
  it('offers a person whose inbox is shared with the caller after me', () => {
    const shared: SearchOperatorValues = {
      ...VALUES,
      people: [{ email: 'team@example.com', name: 'Team' }, ...VALUES.people],
    };
    const offered = (text: string) =>
      searchOperatorCompletions(text, shared).map((row) => row.insert);
    expect(offered('from:me OR from:')).toEqual([
      'from:team@example.com',
      'from:ana@example.com',
    ]);
    expect(offered('from:team@example.com OR from:')).toEqual([
      'from:me',
      'from:ana@example.com',
    ]);
  });

  it('offers me, then people, for the operators that name someone', () => {
    expect(inserts('assignee:')).toEqual([
      'assignee:me',
      'assignee:ana@example.com',
    ]);
  });

  it('offers the caller’s tags, inboxes and channels, quoted when spaced', () => {
    expect(inserts('tag:t')).toEqual(['tag:"Team offsite"', 'tag:Travel']);
    expect(inserts('launch tag:“Team off')).toEqual(['tag:"Team offsite"']);
    expect(inserts('inbox:te')).toEqual(['inbox:team@example.com']);
    expect(inserts('in:#q')).toEqual(['in:#"Q3 launch"']);
    expect(inserts('in:q'), 'without the #').toEqual(['in:#"Q3 launch"']);
    expect(
      inserts('in:Launch'),
      'a whole name without the # already names the channel'
    ).toEqual(['in:#"Q3 launch"'].filter(() => false));
    expect(inserts('in:inbox')).toEqual([]);
    expect(
      searchOperatorCompletions('in:inbox', {
        ...VALUES,
        channels: [{ id: 'c-inbox', name: 'Inbox' }],
      }).map((row) => row.insert),
      'in:inbox is Mail’s view, so the channel of that name stays offered'
    ).toEqual(['in:#Inbox']);
  });

  it('offers people after a minus person operator, writing the minus back', () => {
    expect(inserts('-from:')).toEqual(['-from:me', '-from:ana@example.com']);
    expect(inserts('launch -author:an')).toEqual(['-author:ana@example.com']);
    expect(inserts('-ASSIGNEE:m')).toEqual([
      '-assignee:me',
      '-assignee:ana@example.com',
    ]);
    expect(inserts('-from:me')).toEqual([]);
    expect(
      inserts('-from:me -from:'),
      'a person already left out is not offered again'
    ).toEqual(['-from:ana@example.com']);
    expect(inserts('-tag:F'), 'a minus before a tag leaves out a word').toEqual(
      []
    );
    expect(inserts('--from:')).toEqual([]);
    expect(
      searchOperatorCompletions('-from:', VALUES, {
        kinds: ['channel'],
        operators: ['from'],
      }),
      'find in a channel leaves out no sender'
    ).toEqual([]);
  });

  it('offers only the operators a scoped field applies', () => {
    const scoped = (text: string) =>
      searchOperatorCompletions(text, VALUES, {
        kinds: ['channel'],
        operators: ['from'],
      }).map((row) => row.insert);
    expect(scoped('fr')).toEqual(['from:']);
    expect(scoped('launch from:')).toEqual(['from:me', 'from:ana@example.com']);
    expect(inserts('ana')).toEqual([
      'from:ana@example.com',
      'assignee:ana@example.com',
    ]);
    expect(scoped('ana')).toEqual(['from:ana@example.com']);
    expect(scoped('ty')).toEqual([]);
    expect(scoped('tasks')).toEqual([]);
    expect(scoped('tag:t')).toEqual([]);
    expect(scoped('assignee:')).toEqual([]);
  });

  it("offers a member's channels for an address typed after in:#, by their names", () => {
    const values = {
      ...VALUES,
      channels: [
        { id: 'c1', name: 'Launch', memberAddresses: ['ana@example.com'] },
        { id: 'c2', name: 'Ana Lima', memberAddresses: ['ana@example.com'] },
        { id: 'c3', name: 'Roadmap', memberAddresses: ['bo@example.org'] },
      ],
    };
    const offered = (text: string) =>
      searchOperatorCompletions(text, values).map((row) => row.insert);
    expect(offered('in:#ana@')).toEqual(['in:#Launch', 'in:#"Ana Lima"']);
    expect(offered('in:#ANA@example.com')).toEqual([
      'in:#Launch',
      'in:#"Ana Lima"',
    ]);
    expect(offered('in:#@example.org')).toEqual(['in:#Roadmap']);
    expect(offered('in:#ana')).toEqual(['in:#"Ana Lima"']);
  });

  it('writes a channel as it can be typed, quotes left out', () => {
    const values = {
      ...VALUES,
      channels: [{ id: 'c3', name: 'Launch "beta"' }],
    };
    expect(
      searchOperatorCompletions('in:#launch', values).map((row) => row.insert)
    ).toEqual(['in:#"Launch beta"']);
  });

  it('writes a tag as it can be typed: quotes left out, an emoji alone', () => {
    const values = { ...VALUES, tags: ['Q3 "Plan"', '🔥'] };
    expect(
      searchOperatorCompletions('tag:q3', values).map((row) => row.insert)
    ).toEqual(['tag:"Q3 Plan"']);
    expect(
      searchOperatorCompletions('tag:', values).map((row) => row.insert)
    ).toEqual(['tag:"Q3 Plan"', 'tag:🔥']);
  });

  it('offers the filter a plain word stands for, and the person a name starts', () => {
    expect(inserts('budget tasks')).toEqual(['type:task']);
    expect(inserts('Docs')).toEqual(['type:doc']);
    expect(inserts('mail')).toEqual(['type:email']);
    expect(inserts('unread')).toEqual(['is:unread']);
    // Any word of the name, as Mail's search offers them.
    expect(inserts('ana')).toEqual([
      'from:ana@example.com',
      'assignee:ana@example.com',
    ]);
    expect(inserts('lim')).toEqual([
      'from:ana@example.com',
      'assignee:ana@example.com',
    ]);
    // An accent typed as a combining mark is the same name.
    const jose = {
      ...VALUES,
      people: [{ email: 'jose@example.com', name: 'José Ruiz' }],
    };
    for (const typed of ['José', 'Jose\u0301'])
      expect(
        searchOperatorCompletions(typed, jose).map((row) => row.insert)
      ).toEqual(['from:jose@example.com', 'assignee:jose@example.com']);
    // Too short to look up, finished, or inside a phrase: no rows.
    expect(inserts('an')).toEqual([]);
    expect(inserts('tasks ')).toEqual([]);
    expect(inserts('"tasks')).toEqual([]);
  });

  it('tells channels of one name apart, even typed whole', () => {
    const values = {
      ...VALUES,
      channels: [
        { id: 'c4', name: 'Macronaught', detail: 'leo@example.com' },
        { id: 'c5', name: 'Macronaught', detail: 'Team channel' },
      ],
    };
    const rows = (text: string, bindsChannels = true) =>
      searchOperatorCompletions(text, values, undefined, bindsChannels).map(
        (row) =>
          row.kind === 'channel'
            ? `${row.insert} ${row.channel.id}`
            : row.insert
      );
    expect(rows('in:#macro')).toEqual([
      'in:#Macronaught c4',
      'in:#Macronaught c5',
    ]);
    expect(rows('in:#macronaught')).toEqual([
      'in:#Macronaught c4',
      'in:#Macronaught c5',
    ]);
    // A field that can't keep a pick has nothing to choose once it's whole.
    expect(rows('in:#macro', false)).toHaveLength(2);
    expect(rows('in:#macronaught', false)).toEqual([]);
  });

  it('offers the file types type: takes after its kinds', () => {
    expect(inserts('type:p')).toEqual(['type:pdf']);
    expect(inserts('type:sk')).toEqual(['type:skill']);
    expect(inserts('type:pdf status:'), 'a file type is a document').toEqual(
      []
    );
  });

  it('offers the statuses and priorities of the kinds type: narrows to', () => {
    expect(inserts('type:task status:')).toEqual([
      'status:not_started',
      'status:in_progress',
      'status:in_review',
      'status:completed',
      'status:canceled',
    ]);
    expect(inserts('budget type:call status:')).toEqual([
      'status:missed',
      'status:attended',
      'status:unattended',
    ]);
    expect(inserts('type:call priority:')).toEqual([]);
    expect(inserts('type:task priority:h')).toEqual(['priority:high']);
    expect(
      inserts('type:task type:call status:'),
      'tasks or calls, so the statuses of both'
    ).toHaveLength(8);
    expect(inserts('status:').length).toBe(8);
  });

  it('offers nothing once the operator is whole, whatever its case', () => {
    expect(inserts('type:task')).toEqual([]);
    expect(inserts('assignee:me')).toEqual([]);
    expect(inserts('TYPE:EMAIL')).toEqual([]);
    expect(
      inserts('TYPE:DOC'),
      'a longer value it starts stays offered, as a longer tag does'
    ).toEqual(['type:docx']);
    expect(inserts('priority:High')).toEqual([]);
    expect(inserts('status:In_Progress')).toEqual([]);
  });

  // People in the order the source ranks them, a colleague whose name starts
  // like the last word first.
  const PEOPLE: SearchOperatorValues = {
    ...VALUES,
    people: [
      { email: 'leo@example.com', name: 'Leo Martinez' },
      { email: 'pine@example.com', name: 'Pine Martin' },
      { email: 'gab3admin@example.com', name: 'Gab Test3 Admin' },
      { email: 'gab3@example.com', name: 'Gab Test3' },
    ],
  };
  const rowsFor = (text: string) =>
    searchOperatorCompletions(text, PEOPLE).map((row) => ({
      insert: row.insert,
      replaces: 'replaces' in row ? row.replaces : undefined,
    }));

  it('offers the person a whole name names, replacing the whole name', () => {
    expect(rowsFor('budget Pine Martin')).toEqual([
      { insert: 'from:pine@example.com', replaces: 'Pine Martin' },
      { insert: 'assignee:pine@example.com', replaces: 'Pine Martin' },
    ]);
    // One word still offers everyone it starts a name of, in the source's order.
    expect(rowsFor('martin').map((row) => row.insert)).toEqual([
      'from:leo@example.com',
      'assignee:leo@example.com',
      'from:pine@example.com',
      'assignee:pine@example.com',
    ]);
  });

  it('lists an exact name first, and reads digits in a name', () => {
    expect(rowsFor('gab test3').map((row) => row.insert)).toEqual([
      'from:gab3@example.com',
      'assignee:gab3@example.com',
      'from:gab3admin@example.com',
      'assignee:gab3admin@example.com',
    ]);
  });

  it('goes on with a person operator’s value only while it names someone', () => {
    expect(rowsFor('assignee:Pine Martin')).toEqual([
      { insert: 'assignee:pine@example.com', replaces: 'assignee:Pine Martin' },
    ]);
    expect(rowsFor('launch from:pine mar')).toEqual([
      { insert: 'from:pine@example.com', replaces: 'from:pine mar' },
    ]);
    expect(rowsFor('launch -from:pine mar')).toEqual([
      { insert: '-from:pine@example.com', replaces: '-from:pine mar' },
    ]);
    // A word no one's name goes on with is a word of the search.
    expect(rowsFor('assignee:pine budget')).toEqual([]);
    // A whole `me` is the searcher; the name after it is a word of its own.
    expect(
      rowsFor('assignee:me martin').filter((row) =>
        row.replaces?.startsWith('assignee:')
      )
    ).toEqual([]);
  });

  it('reads no name inside an open phrase or from a number', () => {
    expect(rowsFor('"budget pine martin')).toEqual([]);
    expect(rowsFor('"q3 plan" pine martin').map((row) => row.insert)).toEqual([
      'from:pine@example.com',
      'assignee:pine@example.com',
    ]);
    expect(searchNameBeingTyped('invoice 2026')).toBeUndefined();
    expect(searchNameBeingTyped('gab test3')).toBe('test3');
  });
});

describe('searchOperatorTypedWhole', () => {
  it('knows an operator a row would write, quoted or not', () => {
    expect(searchOperatorTypedWhole('budget in:#launch', VALUES)).toBe(true);
    expect(searchOperatorTypedWhole('in:#"launch"', VALUES)).toBe(true);
    expect(searchOperatorTypedWhole('in:#"Q3 launch"', VALUES)).toBe(true);
    expect(searchOperatorTypedWhole('TYPE:Task', VALUES)).toBe(true);
    expect(searchOperatorTypedWhole('in:#lau', VALUES)).toBe(false);
    expect(searchOperatorTypedWhole('status:in', VALUES)).toBe(false);
    expect(searchOperatorTypedWhole('assignee:ana', VALUES)).toBe(false);
  });

  it('knows a channel’s whole name or a Mail view after in: without a #', () => {
    const values = {
      ...VALUES,
      channels: [
        { id: 'c1', name: 'launch' },
        { id: 'c4', name: 'launch plan' },
        { id: 'c-inbox', name: 'Inbox' },
      ],
    };
    expect(
      searchOperatorTypedWhole('in:launch', values),
      'Enter searches it rather than taking `in:#"launch plan"`'
    ).toBe(true);
    expect(searchOperatorTypedWhole('in:"Q3 launch"', VALUES)).toBe(true);
    expect(
      searchOperatorTypedWhole('in:inbox', values),
      'Mail’s view, though the Inbox channel is offered'
    ).toBe(true);
    expect(searchOperatorTypedWhole('in:sent', VALUES)).toBe(true);
    expect(searchOperatorTypedWhole('in:lau', values)).toBe(false);
  });
});
