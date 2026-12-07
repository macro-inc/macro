import { ThrownResultError } from '@core/util/result';
import { searchWantsAWord } from '@queries/soup/search-refusal';
import { expect, it } from 'vitest';
import { searchErrorResponse } from './client';

const refusal = (body: string, status = 400) =>
  searchErrorResponse(new Response(body, { status }));

it('words the refusal of operators alone so it reads as waiting for a word', async () => {
  const error = await refusal(
    JSON.stringify({
      message:
        'type a word to search for beside the operators; only a search of email alone runs on operators alone',
    })
  );
  expect(error.code).toBe('OPERATORS_NEED_A_WORD');
  expect(searchWantsAWord(new ThrownResultError([error]))).toBe(true);
});

it('keeps every other refusal a failed search', async () => {
  const other = await refusal(
    JSON.stringify({ message: 'a search holds at most 5 distinct names' })
  );
  expect(other).toEqual({
    code: 'HTTP_ERROR',
    message: 'a search holds at most 5 distinct names',
  });
  expect(searchWantsAWord(new ThrownResultError([other]))).toBe(false);
  expect((await refusal('', 500)).code).toBe('SERVER_ERROR');
  expect((await refusal('not json')).message).toBe('not json');
});
