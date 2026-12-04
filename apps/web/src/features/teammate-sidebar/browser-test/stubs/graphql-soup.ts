// The GraphQL reads, answered on the page: `answerGraphql` names what an
// operation returns, and the real live queries read it through a client that
// never reaches a server.
import {
  Client,
  type Exchange,
  getOperationName,
  makeErrorResult,
  makeResult,
  type Operation,
} from '@urql/core';
import { filter, map, pipe } from 'wonka';

export * from '../../../../lib/service-clients/service-storage/graphql-soup';

type Answer = (variables: Record<string, unknown>) => Record<string, unknown>;

const answers = new Map<string, Answer>();

/** What the operation named `name` returns for its variables. */
export function answerGraphql(name: string, answer: Answer) {
  answers.set(name, answer);
}

function respond(operation: Operation) {
  const name = getOperationName(operation.query) ?? '';
  const answer = answers.get(name);
  if (!answer)
    return makeErrorResult(
      operation,
      new Error(`The fixture does not answer ${name}`)
    );
  return makeResult(operation, {
    data: answer(operation.variables as Record<string, unknown>),
  });
}

const fixtureExchange: Exchange = () => (operations) =>
  pipe(
    operations,
    filter((operation) => operation.kind !== 'teardown'),
    map(respond)
  );

const client = new Client({
  url: '/__fixture/graphql',
  exchanges: [fixtureExchange],
});

export function getGraphqlSoupClient(): Client {
  return client;
}
