import { err } from 'neverthrow';
import { expect, it } from 'vitest';
import { loadResult } from './block';

it.each([
  ['a file still being prepared', 'PREVIEW_PENDING', 'PENDING'],
  ['a file that can’t be previewed', 'PREVIEW_FAILED', 'FAILED'],
])(
  'loads %s as its own state rather than invalid',
  async (_file, code, loadError) => {
    const result = await loadResult(
      Promise.resolve(err([{ code, message: 'The document can’t be shown' }]))
    );

    expect(result.isErr() && result.error.map(({ code }) => code)).toEqual([
      loadError,
    ]);
  }
);
