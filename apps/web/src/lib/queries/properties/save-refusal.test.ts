import { CombinedError } from '@urql/core';
import { GraphQLError } from 'graphql';
import { describe, expect, it } from 'vitest';
import { PropertyWriteRefused, propertySaveRefusal } from './save-refusal';

const refused = (message: string, code?: string) =>
  new CombinedError({
    graphQLErrors: [
      new GraphQLError(message, { extensions: code ? { code } : {} }),
    ],
  });

describe("a refused property save's message", () => {
  it("is the server's text for a coded refusal, sent now or from the queue", () => {
    expect(
      propertySaveRefusal(
        refused(
          'A task can have one agent: Bid Assistant is already assigned',
          'BAD_REQUEST'
        )
      )
    ).toBe('A task can have one agent: Bid Assistant is already assigned');
    expect(
      propertySaveRefusal(
        new PropertyWriteRefused(
          '[GraphQL] You can’t assign this agent',
          'BAD_REQUEST'
        )
      )
    ).toBe('You can’t assign this agent');
  });

  it('is nothing for a fault, a network failure or an uncoded error', () => {
    expect(
      propertySaveRefusal(refused('property write failed', 'INTERNAL'))
    ).toBeUndefined();
    expect(
      propertySaveRefusal(refused('the write was refused'))
    ).toBeUndefined();
    expect(
      propertySaveRefusal(
        new CombinedError({ networkError: new Error('offline') })
      )
    ).toBeUndefined();
    expect(
      propertySaveRefusal(new PropertyWriteRefused('lost', undefined))
    ).toBeUndefined();
    expect(propertySaveRefusal(new Error('boom'))).toBeUndefined();
  });
});
