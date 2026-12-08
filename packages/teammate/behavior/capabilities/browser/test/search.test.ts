import { expect, test } from 'bun:test';
import type { Macro } from '@macro-inc/sdk';
import type { Trace } from '../../../agent/trace.ts';
import { searchWeb } from '../index.ts';

test("searchWeb asks Macro's search service, capped, and records only the result count", async () => {
  const asked: { query: string; maxResults: number | undefined }[] = [];
  const macro = {
    web: {
      search: async (
        query: string,
        options: { readonly maxResults?: number }
      ) => {
        asked.push({ query, maxResults: options.maxResults });
        return {
          results: [
            {
              title: 'Pricing',
              url: 'https://slack.com/pricing',
              snippet: 'Pro is $8.75',
              score: 0.9,
            },
          ],
        };
      },
    },
  } as unknown as Macro;
  const spans: { name: string; fields: Record<string, unknown> }[] = [];
  const trace: Trace = (name, run) => {
    const fields: Record<string, unknown> = {};
    spans.push({ name, fields });
    return run({
      set: (key, value) => {
        fields[key] = value;
      },
      traceparent: () => undefined,
    });
  };

  const results = await searchWeb(
    { macro: async () => macro, trace },
    { query: 'slack pricing', maxResults: 50 }
  );

  expect(results).toEqual([
    {
      title: 'Pricing',
      url: 'https://slack.com/pricing',
      snippet: 'Pro is $8.75',
    },
  ]);
  expect(asked).toEqual([{ query: 'slack pricing', maxResults: 10 }]);
  expect(spans).toEqual([
    { name: 'browser.search_web', fields: { 'browser.search_results': 1 } },
  ]);
});
