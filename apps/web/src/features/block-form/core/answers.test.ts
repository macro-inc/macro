import { describe, expect, it } from 'vitest';
import {
  answerProblem,
  answersOf,
  endsWithBooking,
  isAnswered,
  nextStep,
  previousSectionIndex,
  questionSectionIndices,
  type SubmittedAnswer,
  sectionProblems,
  submissionAnswers,
} from './answers';
import { DEMO_WORK_EMAIL_QUESTION_ID, qualifiesForDemo } from './demo-request';
import type {
  FormCellValue,
  FormColumn,
  FormLayout,
  FormQuestion,
} from './form-model';

const NAME = 'column-name';
const TEAM = 'column-team';
const DIET = 'column-diet';
const CONTRACTOR = 'option-contractor';
const EMPLOYEE = 'option-employee';

describe('demo booking eligibility', () => {
  const evaluation = '01a25289-9e72-7599-97ab-3345c6556842';
  const exploring = '01a25289-9e72-7599-97ab-41b4201f6680';
  const support = '01a25289-9e72-7599-97ab-3f83fe53a812';
  const solo = '01a25284-06a2-72dc-a346-2a01385d7d06';
  const twoToFour = '01a25284-06a2-72dc-a346-2ea3f47a2d78';
  const fiveToTen = '01a25284-06a2-72dc-a346-30d2addb8c2c';

  function request(
    reason: string,
    size: string,
    email = 'guest@demo.test'
  ): SubmittedAnswer[] {
    return [
      {
        question: '01a25289-ca76-744c-aa09-b215b74c810e',
        value: { type: 'options', value: [{ id: reason }] },
      },
      {
        question: '01a25284-076d-7778-ac4e-dec1b91de390',
        value: { type: 'options', value: [{ id: size }] },
      },
      {
        question: DEMO_WORK_EMAIL_QUESTION_ID,
        value: { type: 'text', value: email },
      },
    ];
  }

  const reachable = async () =>
    Response.json({
      Status: 0,
      Answer: [{ type: 15, data: '10 mx.demo.test.' }],
    });

  it.each([
    ['an evaluating team of 2–4', request(evaluation, twoToFour)],
    ['an evaluating team of 5–10', request(evaluation, fiveToTen)],
    ['an exploring team of 2–4', request(exploring, twoToFour)],
    ['an exploring team of 5–10', request(exploring, fiveToTen)],
  ])('offers a calendar to %s', async (_, answers) => {
    expect(await qualifiesForDemo(answers, reachable)).toBe(true);
  });

  it.each([
    ['a solo evaluation', request(evaluation, solo)],
    ['a solo explorer', request(exploring, solo)],
    ['a support request', request(support, fiveToTen)],
    ['a missing reason', request(evaluation, twoToFour).slice(1)],
    ['a blocked domain', request(exploring, twoToFour, 'user@example.com')],
  ])('keeps %s in review', async (_, answers) => {
    expect(await qualifiesForDemo(answers, reachable)).toBe(false);
  });

  it('falls back to review when the mail server lookup fails', async () => {
    const unavailable = async () => new Response(null, { status: 503 });
    expect(
      await qualifiesForDemo(request(exploring, twoToFour), unavailable)
    ).toBe(false);
  });
});

const layout: FormLayout = {
  sections: [
    {
      id: 'about',
      title: 'About you',
      description: '',
      kind: 'questions',
      gateRules: null,
      gateMessage: '',
      showWhen: null,
      bookingTarget: null,
      questions: [
        {
          id: 'q-name',
          columnId: NAME,
          helpText: '',
          required: true,
          widget: 'short',
        },
        {
          id: 'q-team',
          columnId: TEAM,
          helpText: '',
          required: false,
          widget: 'choice',
        },
      ],
    },
    {
      id: 'eligibility',
      title: 'Eligibility',
      description: '',
      kind: 'gate',
      gateRules: {
        conjunction: 'and',
        conditions: [
          {
            kind: 'condition',
            column: TEAM,
            test: {
              kind: 'options',
              operator: 'isNoneOf',
              options: [CONTRACTOR],
            },
          },
        ],
      },
      gateMessage: 'The offsite is for employees.',
      showWhen: null,
      bookingTarget: null,
      questions: [],
    },
    {
      id: 'details',
      title: 'Details',
      description: '',
      kind: 'questions',
      gateRules: null,
      gateMessage: '',
      showWhen: null,
      bookingTarget: null,
      questions: [
        {
          id: 'q-diet',
          columnId: DIET,
          helpText: '',
          required: true,
          widget: 'paragraph',
        },
      ],
    },
  ],
};

const columns = new Map<string, FormColumn>([
  [NAME, { id: NAME, name: 'Name', kind: { type: 'text' }, options: [] }],
  [
    TEAM,
    {
      id: TEAM,
      name: 'Team',
      kind: { type: 'select', multi: false },
      options: [
        { id: CONTRACTOR, label: 'Contractor', color: null },
        { id: EMPLOYEE, label: 'Employee', color: null },
      ],
    },
  ],
  [DIET, { id: DIET, name: 'Diet', kind: { type: 'text' }, options: [] }],
]);

describe('nextStep', () => {
  it('walks a passing respondent through every section to submit, and stops a failing one at the gate', () => {
    expect(nextStep(layout, -1, {})).toEqual({ kind: 'section', index: 0 });
    expect(
      nextStep(layout, 0, {
        'q-name': { type: 'text', value: 'Ada' },
        'q-team': { type: 'options', value: [{ id: EMPLOYEE }] },
      })
    ).toEqual({ kind: 'section', index: 2 });
    expect(nextStep(layout, 2, {})).toEqual({ kind: 'submit' });
    expect(
      nextStep(layout, 0, {
        'q-name': { type: 'text', value: 'Ada' },
        'q-team': { type: 'options', value: [{ id: CONTRACTOR }] },
      })
    ).toEqual({
      kind: 'stop',
      sectionId: 'eligibility',
      message: 'The offsite is for employees.',
    });
  });

  it('stops someone who skipped the question a gate tests', () => {
    expect(
      nextStep(layout, 0, { 'q-name': { type: 'text', value: 'Ada' } })
    ).toEqual({
      kind: 'stop',
      sectionId: 'eligibility',
      message: 'The offsite is for employees.',
    });
  });

  it('checks a gate against the trimmed answer that would be sent', () => {
    const yes: FormLayout = {
      sections: [
        { ...layout.sections[0] },
        {
          ...layout.sections[1],
          gateRules: {
            conjunction: 'and',
            conditions: [
              {
                kind: 'condition',
                column: NAME,
                test: { kind: 'text', operator: 'is', value: 'yes' },
              },
            ],
          },
        },
        { ...layout.sections[2] },
      ],
    };
    expect(
      nextStep(yes, 0, { 'q-name': { type: 'text', value: 'Yes \n' } })
    ).toEqual({ kind: 'section', index: 2 });
  });

  it('reports a gate testing a question no longer before it as an update in progress, never its stop message', () => {
    const stale: FormLayout = {
      sections: [
        {
          ...layout.sections[0],
          questions: layout.sections[0].questions.filter(
            (question) => question.columnId !== TEAM
          ),
        },
        layout.sections[1],
        layout.sections[2],
      ],
    };
    expect(
      nextStep(stale, 0, { 'q-name': { type: 'text', value: 'Ada' } })
    ).toEqual({ kind: 'updating' });
  });

  it('goes back over gates to the previous questions section', () => {
    expect(previousSectionIndex(layout, 2, {})).toBe(0);
    expect(previousSectionIndex(layout, 0, {})).toBeUndefined();
    expect(questionSectionIndices(layout, {})).toEqual([0, 2]);
  });
});

describe('validation', () => {
  it('allows a local file URL only for a file question in author preview', () => {
    const question: FormQuestion = {
      id: 'attachment',
      columnId: 'files',
      helpText: '',
      required: true,
      widget: 'file',
    };
    const column: FormColumn = {
      id: 'files',
      name: 'Attachment',
      kind: { type: 'link' },
      options: [],
    };
    const value: FormCellValue = {
      type: 'link',
      value: ['blob:https://macro.com/preview-file'],
    };
    expect(answerProblem(question, column, value, 'preview')).toBeUndefined();
    expect(answerProblem(question, column, value)).toBe(
      'Enter a full link starting with https://'
    );
    expect(
      answerProblem({ ...question, widget: 'url' }, column, value, 'preview')
    ).toBe('Enter a full link starting with https://');
  });

  it('reports required and malformed answers of a section', () => {
    expect(
      sectionProblems(layout.sections[0], columns, {
        'q-team': { type: 'options', value: [{ id: 'gone' }] },
      })
    ).toEqual([
      { questionId: 'q-name', message: 'This question is required.' },
      { questionId: 'q-team', message: 'That option is no longer available.' },
    ]);
    expect(
      sectionProblems(layout.sections[0], columns, {
        'q-name': { type: 'text', value: '   ' },
      })
    ).toEqual([
      { questionId: 'q-name', message: 'This question is required.' },
    ]);
  });

  it('checks links, numbers, dates and single choices', () => {
    const question = {
      id: 'q',
      columnId: 'c',
      helpText: '',
      required: false,
      widget: null,
    };
    const link: FormColumn = {
      id: 'c',
      name: 'Site',
      kind: { type: 'link' },
      options: [],
    };
    expect(
      answerProblem(question, link, { type: 'link', value: ['example.com'] })
    ).toBe('Enter a full link starting with https://');
    expect(
      answerProblem(question, link, {
        type: 'link',
        value: ['https://example.com'],
      })
    ).toBeUndefined();
    const number: FormColumn = { ...link, kind: { type: 'number' } };
    expect(
      answerProblem(question, number, { type: 'number', value: Number.NaN })
    ).toBe('Enter a number.');
    const date: FormColumn = { ...link, kind: { type: 'date' } };
    expect(
      answerProblem(question, date, { type: 'date', value: 'not a date' })
    ).toBe('Enter a valid date.');
    const trip: FormColumn = { ...link, kind: { type: 'date_range' } };
    expect(
      answerProblem(question, trip, {
        type: 'date_range',
        value: { start: '2026-03-05T00:00:00Z', end: '2026-03-01T00:00:00Z' },
      })
    ).toBe('The end date can’t be before the start date.');
    expect(
      answerProblem(question, trip, {
        type: 'date_range',
        value: { start: '2026-03-01T00:00:00Z', end: '2026-03-01T00:00:00Z' },
      })
    ).toBeUndefined();
    const person: FormColumn = {
      ...link,
      kind: { type: 'entity', target: 'USER', multi: false },
    };
    expect(
      answerProblem(question, person, {
        type: 'entities',
        value: [
          { entityType: 'USER', entityId: 'a' },
          { entityType: 'USER', entityId: 'b' },
        ],
      })
    ).toBe('Choose one.');
  });

  it('treats clear, blank text and empty lists as unanswered', () => {
    expect(isAnswered(undefined)).toBe(false);
    expect(isAnswered({ type: 'clear' })).toBe(false);
    expect(isAnswered({ type: 'text', value: ' ' })).toBe(false);
    expect(isAnswered({ type: 'options', value: [] })).toBe(false);
    expect(isAnswered({ type: 'boolean', value: false })).toBe(true);
    expect(isAnswered({ type: 'number', value: 0 })).toBe(true);
  });
});

describe('submissionAnswers', () => {
  const answers = {
    'q-name': { type: 'text' as const, value: '  Ada  ' },
    'q-team': { type: 'options' as const, value: [] },
  };

  it('sends what was answered on a first submission, trimmed', () => {
    expect(submissionAnswers(layout, answers, 'create')).toEqual([
      { question: 'q-name', value: { type: 'text', value: 'Ada' } },
    ]);
  });

  it('clears every unanswered question on an edit', () => {
    expect(submissionAnswers(layout, answers, 'edit')).toEqual([
      { question: 'q-name', value: { type: 'text', value: 'Ada' } },
      { question: 'q-team', value: { type: 'clear' } },
      { question: 'q-diet', value: { type: 'clear' } },
    ]);
  });

  it('reads a stored response back into memory without its cleared cells', () => {
    expect(
      answersOf([
        { question: 'q-name', value: { type: 'text', value: 'Ada' } },
        { question: 'q-diet', value: { type: 'clear' } },
      ])
    ).toEqual({ 'q-name': { type: 'text', value: 'Ada' } });
  });
});

describe('a booking step', () => {
  const booked: FormLayout = {
    sections: [
      ...layout.sections,
      {
        id: 'call',
        title: 'Book a call',
        description: '',
        kind: 'booking',
        gateRules: null,
        gateMessage: '',
        showWhen: null,
        // A respondent's detail never carries the target.
        bookingTarget: null,
        questions: [],
      },
    ],
  };

  it('is not a screen before submitting: the last questions section submits', () => {
    expect(nextStep(booked, 2, {})).toEqual({ kind: 'submit' });
    expect(questionSectionIndices(booked, {})).toEqual([0, 2]);
    expect(endsWithBooking(booked)).toBe(true);
    expect(endsWithBooking(layout)).toBe(false);
  });
});

describe('a section shown only when earlier answers pass its condition', () => {
  const ROLE = 'column-role';
  const LANGUAGE = 'column-language';
  const TOOL = 'column-tool';
  const NOTE = 'column-note';
  const ENGINEER = 'option-engineer';
  const DESIGNER = 'option-designer';

  const branching: FormLayout = {
    sections: [
      {
        id: 'about',
        title: 'About you',
        description: '',
        kind: 'questions',
        gateRules: null,
        gateMessage: '',
        showWhen: null,
        bookingTarget: null,
        questions: [
          {
            id: 'q-role',
            columnId: ROLE,
            helpText: '',
            required: true,
            widget: 'choice',
          },
        ],
      },
      {
        id: 'engineering',
        title: 'Engineering',
        description: '',
        kind: 'questions',
        gateRules: null,
        gateMessage: '',
        showWhen: {
          conjunction: 'and',
          conditions: [
            {
              kind: 'condition',
              column: ROLE,
              test: {
                kind: 'options',
                operator: 'isAnyOf',
                options: [ENGINEER],
              },
            },
          ],
        },
        bookingTarget: null,
        questions: [
          {
            id: 'q-language',
            columnId: LANGUAGE,
            helpText: '',
            required: true,
            widget: 'short',
          },
        ],
      },
      {
        id: 'design',
        title: 'Design',
        description: '',
        kind: 'questions',
        gateRules: null,
        gateMessage: '',
        showWhen: {
          conjunction: 'and',
          conditions: [
            {
              kind: 'condition',
              column: ROLE,
              test: {
                kind: 'options',
                operator: 'isAnyOf',
                options: [DESIGNER],
              },
            },
          ],
        },
        bookingTarget: null,
        questions: [
          {
            id: 'q-tool',
            columnId: TOOL,
            helpText: '',
            required: true,
            widget: 'short',
          },
        ],
      },
      {
        id: 'fit',
        title: 'Fit',
        description: '',
        kind: 'gate',
        gateRules: {
          conjunction: 'or',
          conditions: [
            {
              kind: 'condition',
              column: LANGUAGE,
              test: { kind: 'text', operator: 'is', value: 'Rust' },
            },
            {
              kind: 'condition',
              column: TOOL,
              test: { kind: 'presence', operator: 'isNotEmpty' },
            },
          ],
        },
        gateMessage: 'Not a fit yet.',
        showWhen: null,
        bookingTarget: null,
        questions: [],
      },
      {
        id: 'wrap-up',
        title: 'Anything else',
        description: '',
        kind: 'questions',
        gateRules: null,
        gateMessage: '',
        showWhen: null,
        bookingTarget: null,
        questions: [
          {
            id: 'q-note',
            columnId: NOTE,
            helpText: '',
            required: false,
            widget: 'paragraph',
          },
        ],
      },
    ],
  };

  it('leads an engineer through the engineering section and a designer through the design one', () => {
    expect(
      nextStep(branching, 0, {
        'q-role': { type: 'options', value: [{ id: ENGINEER }] },
      })
    ).toEqual({ kind: 'section', index: 1 });
    expect(
      nextStep(branching, 1, {
        'q-role': { type: 'options', value: [{ id: ENGINEER }] },
        'q-language': { type: 'text', value: 'Rust' },
      })
    ).toEqual({ kind: 'section', index: 4 });
    expect(
      nextStep(branching, 0, {
        'q-role': { type: 'options', value: [{ id: DESIGNER }] },
      })
    ).toEqual({ kind: 'section', index: 2 });
    expect(
      nextStep(branching, 2, {
        'q-role': { type: 'options', value: [{ id: DESIGNER }] },
        'q-tool': { type: 'text', value: 'Figma' },
      })
    ).toEqual({ kind: 'section', index: 4 });
  });

  it('skips every conditional section for someone who left the question unanswered', () => {
    expect(nextStep(branching, 0, {})).toEqual({
      kind: 'stop',
      sectionId: 'fit',
      message: 'Not a fit yet.',
    });
  });

  it('counts and steps back over only the sections shown', () => {
    const engineer = {
      'q-role': { type: 'options' as const, value: [{ id: ENGINEER }] },
    };
    const designer = {
      'q-role': { type: 'options' as const, value: [{ id: DESIGNER }] },
    };
    expect(questionSectionIndices(branching, engineer)).toEqual([0, 1, 4]);
    expect(questionSectionIndices(branching, designer)).toEqual([0, 2, 4]);
    expect(previousSectionIndex(branching, 4, engineer)).toBe(1);
    expect(previousSectionIndex(branching, 4, designer)).toBe(2);
    expect(previousSectionIndex(branching, 2, designer)).toBe(0);
  });

  it('lets a gate read no answer typed into a section that is now skipped', () => {
    // Answered as an engineer, then went back and chose designer.
    expect(
      nextStep(branching, 2, {
        'q-role': { type: 'options', value: [{ id: DESIGNER }] },
        'q-language': { type: 'text', value: 'Rust' },
      })
    ).toEqual({ kind: 'stop', sectionId: 'fit', message: 'Not a fit yet.' });
  });

  it('sends nothing from a skipped section on a first submission, and clears it on an edit', () => {
    const answers = {
      'q-role': { type: 'options' as const, value: [{ id: DESIGNER }] },
      'q-language': { type: 'text' as const, value: 'Rust' },
      'q-tool': { type: 'text' as const, value: 'Figma' },
    };
    expect(submissionAnswers(branching, answers, 'create')).toEqual([
      {
        question: 'q-role',
        value: { type: 'options', value: [{ id: DESIGNER }] },
      },
      { question: 'q-tool', value: { type: 'text', value: 'Figma' } },
    ]);
    expect(submissionAnswers(branching, answers, 'edit')).toEqual([
      {
        question: 'q-role',
        value: { type: 'options', value: [{ id: DESIGNER }] },
      },
      { question: 'q-language', value: { type: 'clear' } },
      { question: 'q-tool', value: { type: 'text', value: 'Figma' } },
      { question: 'q-note', value: { type: 'clear' } },
    ]);
  });

  it('reports a condition on a question no longer before it as an update in progress', () => {
    const stale: FormLayout = {
      sections: [
        { ...branching.sections[0], questions: [] },
        ...branching.sections.slice(1),
      ],
    };
    expect(nextStep(stale, 0, {})).toEqual({ kind: 'updating' });
  });
});
