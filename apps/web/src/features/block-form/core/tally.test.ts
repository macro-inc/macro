import { describe, expect, it } from 'vitest';
import type { FormDetail } from './form-model';
import { pollBodyHeight } from './poll-card-layout';
import { pollBars, pollOf, pollSummary } from './tally';

const lunch: FormDetail = {
  form: {
    id: 'poll',
    name: 'Lunch?',
    description: '',
    ownerId: 'macro|owner@example.com',
    databaseId: 'database',
    tableId: 'table',
    audience: 'members',
    status: 'open',
    closesAt: null,
    tallyVisible: true,
    responsesVisible: false,
    anonymous: false,
    confirmationMessage: '',
    branding: { logoFileId: null, coverFileId: null, accentColor: null },
    submittedColumnId: null,
    respondentColumnId: null,
  },
  layout: {
    sections: [
      {
        id: 'section',
        title: '',
        description: '',
        kind: 'questions',
        gateRules: null,
        gateMessage: '',
        showWhen: null,
        bookingTarget: null,
        questions: [
          {
            id: 'question',
            columnId: 'answer',
            helpText: '',
            required: true,
            widget: 'choice',
          },
        ],
      },
    ],
  },
  columns: [
    {
      id: 'answer',
      name: 'Answer',
      kind: { type: 'select', multi: false },
      options: [
        { id: 'tacos', label: 'Tacos', color: null },
        { id: 'pho', label: 'Pho', color: null },
        { id: 'salad', label: 'Salad', color: null },
      ],
    },
  ],
  access: 'view',
  tableGone: false,
};

describe('polls', () => {
  it('reads a one-question choice form with visible results as a poll, with a bar per option', () => {
    const poll = pollOf(lunch);
    expect(poll?.multi).toBe(false);
    expect(
      pollBars(
        poll!,
        new Map([
          ['tacos', 12],
          ['pho', 7],
        ]),
        19,
        ['pho']
      )
    ).toEqual([
      {
        optionId: 'tacos',
        label: 'Tacos',
        count: 12,
        percent: 63,
        mine: false,
      },
      { optionId: 'pho', label: 'Pho', count: 7, percent: 37, mine: true },
      { optionId: 'salad', label: 'Salad', count: 0, percent: 0, mine: false },
    ]);
    expect(pollSummary(19, false)).toBe('19 votes · one vote each');
    expect(pollSummary(1, true)).toBe('1 vote · multiple answers');
  });

  it('is not a poll with hidden results, several questions, or a non-choice question', () => {
    expect(
      pollOf({ ...lunch, form: { ...lunch.form, tallyVisible: false } })
    ).toBe(undefined);
    expect(
      pollOf({
        ...lunch,
        columns: [{ ...lunch.columns[0], kind: { type: 'text' } }],
      })
    ).toBe(undefined);
    expect(
      pollOf({
        ...lunch,
        layout: {
          sections: [
            {
              ...lunch.layout.sections[0],
              questions: [
                ...lunch.layout.sections[0].questions,
                {
                  id: 'other',
                  columnId: 'answer',
                  helpText: '',
                  required: false,
                  widget: null,
                },
              ],
            },
          ],
        },
      })
    ).toBe(undefined);
  });
});

it('reserves count-dependent space', () => {
  expect(pollBodyHeight({ poll: { optionCount: 2 } })).toBe('13.125rem');
  expect(pollBodyHeight({ poll: { optionCount: 4 } })).toBe('19.625rem');
  expect(pollBodyHeight({ poll: { optionCount: 20 } })).toBe('71.625rem');
});

it.each([
  undefined,
  null,
  {},
  { view: { x: 0, y: 0, scale: 1 } },
  { poll: null },
  { poll: { optionCount: '3' } },
  { poll: { optionCount: 1 } },
  { poll: { optionCount: 21 } },
  { poll: { optionCount: 2.5 } },
])('keeps old or invalid preview data compatible: %j', (data) => {
  expect(pollBodyHeight(data)).toBeUndefined();
});
