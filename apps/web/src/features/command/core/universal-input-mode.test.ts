import { expect, it } from 'vitest';
import {
  shouldUseUniversalInput,
  shouldUseUniversalInputForSearch,
} from './universal-input-mode';

it.each([
  ['investor update', false],
  ['email julia tomorrow', false],
  ['a b c d e f g h i j k l m n', false],
  ['dinner with julia tomorrow at 9pm', false],
  ['dinner with julia tomorrow at 9:30pm', true],
  ['a'.repeat(33), false],
  ['a'.repeat(34), true],
  [`  ${'a'.repeat(33)}  `, false],
  ['   investor update   ', false],
])('chooses the input mode for %s', (text, expected) => {
  expect(shouldUseUniversalInput(text)).toBe(expected);
});

it('leaves typed search operators out of the phone Search length', () => {
  const operators = 'type:task assignee:me status:in_progress';
  expect(shouldUseUniversalInputForSearch(operators)).toBe(false);
  expect(shouldUseUniversalInput(operators)).toBe(true);
  expect(
    shouldUseUniversalInputForSearch(
      'type:task review the launch plan with the whole team'
    )
  ).toBe(true);
  expect(shouldUseUniversalInputForSearch(operators, true)).toBe(true);
  // Text without operators counts as typed, spaces included.
  const spaced = `${'a'.repeat(16)}  ${'b'.repeat(16)}`;
  expect(shouldUseUniversalInputForSearch(spaced)).toBe(
    shouldUseUniversalInput(spaced)
  );
  // An operator still being typed doesn't promote the search either.
  expect(
    shouldUseUniversalInputForSearch('quarterly financial planning type:')
  ).toBe(false);
});

it('leaves operators the search reads as words out of the composer length', () => {
  // `from:` doesn't narrow documents, so beside `type:doc` the senders are
  // words to find, but they are still operators, not a request.
  expect(
    shouldUseUniversalInputForSearch(
      'type:doc from:someone@example.com OR from:me'
    )
  ).toBe(false);
  expect(
    shouldUseUniversalInputForSearch(
      'type:doc from:someone.with.a.long.name@example.com'
    )
  ).toBe(false);
  // A quoted value is one token, spaces and all.
  expect(
    shouldUseUniversalInputForSearch(
      'type:doc subject:"quarterly planning review for the board meeting"'
    )
  ).toBe(false);
  expect(
    shouldUseUniversalInputForSearch(
      'type:doc from:"Ana Smith" OR from:"Bob Jones" OR from:"Cat Lee" OR from:"Dan Wu"'
    )
  ).toBe(false);
  // A quoted phrase that isn't an operator still counts.
  expect(
    shouldUseUniversalInputForSearch(
      'type:doc "quarterly planning review for the board"'
    )
  ).toBe(true);
  // A name the search doesn't know is a word, as it is to the search.
  expect(
    shouldUseUniversalInputForSearch(
      'type:doc form:someone@example.com OR form:me'
    )
  ).toBe(true);
});

it('reads one long word, such as an address, link or id, as what to find', () => {
  const address = 'someone.with.a.long.name+tag@example.com';
  expect(shouldUseUniversalInput(address)).toBe(true);
  expect(shouldUseUniversalInputForSearch(address)).toBe(false);
  expect(shouldUseUniversalInputForSearch(`  ${address}  `)).toBe(false);
  expect(shouldUseUniversalInputForSearch(`type:channel ${address}`)).toBe(
    false
  );
  expect(
    shouldUseUniversalInputForSearch(
      'https://example.com/a/long/path?with=a-query'
    )
  ).toBe(false);
  expect(
    shouldUseUniversalInputForSearch('0195f2a4-7c1e-7b3a-9d4e-2f6a8b1c3d5e')
  ).toBe(false);
  // A request that names someone by address is still a request.
  expect(
    shouldUseUniversalInputForSearch(`message ${address} about the launch`)
  ).toBe(true);
  // A draft the composer already holds stays there when edited to one word.
  expect(shouldUseUniversalInputForSearch(address, true)).toBe(true);
  // Chinese, Japanese and Thai write a whole request without spaces.
  for (const request of [
    '明日の午後三時に田中さんと来週の製品発表について話す会議を設定してください',
    '请帮我安排明天下午三点和产品团队讨论下周发布会的会议并通知所有相关人员参加',
    'ช่วยนัดประชุมกับทีมขายพรุ่งนี้บ่ายสามโมงเพื่อคุยเรื่องแผนงานไตรมาสหน้า',
  ])
    expect(shouldUseUniversalInputForSearch(request)).toBe(true);
});

it('leaves an OR joining two operators out of the words', () => {
  const id = '0195f2a4-7c1e-7b3a-9d4e-2f6a8b1c3d5e';
  // The phone's Type, From and Tag buttons write a second value this way.
  expect(shouldUseUniversalInputForSearch(`type:task OR type:doc ${id}`)).toBe(
    false
  );
  expect(
    shouldUseUniversalInputForSearch(
      `from:ana@example.com or from:bo@example.com ${id}`
    )
  ).toBe(false);
  // An OR between words is one of the words.
  expect(shouldUseUniversalInputForSearch(`invoice OR ${id}`)).toBe(true);
});

it('keeps a shorter edited draft in composer mode until cleared', () => {
  expect(shouldUseUniversalInput('email julia', true)).toBe(true);
  expect(shouldUseUniversalInput(' \n ', true)).toBe(false);
});

it("doesn't count an opener's bound token toward the composer length", () => {
  const binding = {
    token: 'tag:🎉',
    tags: [{ propertyId: 'prop-1', optionId: 'opt-1' }],
  };
  const text = 'tag:🎉 quarterly planning review notes';
  expect(shouldUseUniversalInputForSearch(text, false, [binding])).toBe(false);
});
