import { err } from 'neverthrow';
import { expect, it } from 'vitest';
import { loadResult } from './block';

it('loads a file still being prepared as pending rather than invalid', async () => {
  const result = await loadResult(
    Promise.resolve(
      err([
        {
          code: 'PREVIEW_PENDING',
          message: 'The document is not ready to view',
        },
      ])
    )
  );

  expect(result.isErr() && result.error.map(({ code }) => code)).toEqual([
    'PENDING',
  ]);
});
