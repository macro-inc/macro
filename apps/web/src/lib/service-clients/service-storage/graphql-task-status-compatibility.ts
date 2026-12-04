import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { stringifyDocument } from '@urql/core';
import { getOperationAST, Kind, parse } from 'graphql';
import { SetEntityPropertyDocument } from './graphql/generated/graphql';

/** Retry only a schema-rejected Status command, before a queue runner settles it. */
export async function retryLegacyTaskStatus(
  init: RequestInit,
  response: Response,
  send: (init: RequestInit) => Promise<Response>
): Promise<Response | undefined> {
  if (typeof init.body !== 'string' || !init.body.includes('SetTaskProperty'))
    return;
  if (response.status !== 200 && response.status !== 400) return;
  let payload: unknown;
  try {
    payload = JSON.parse(init.body);
  } catch {
    return;
  }
  if (!payload || typeof payload !== 'object' || !('variables' in payload))
    return;
  const variables = payload.variables;
  if (!variables || typeof variables !== 'object' || !('input' in variables))
    return;
  const input = variables.input;
  if (
    !input ||
    typeof input !== 'object' ||
    !('propertyDefinitionId' in input) ||
    input.propertyDefinitionId !== SYSTEM_PROPERTY_IDS.STATUS ||
    ('addIds' in input && input.addIds != null) ||
    ('removeIds' in input && input.removeIds != null)
  )
    return;

  let rejected: unknown;
  try {
    const text = await response.clone().text();
    if (!text.includes('setTaskProperty')) return;
    rejected = JSON.parse(text);
  } catch {
    return;
  }
  if (
    !rejected ||
    typeof rejected !== 'object' ||
    ('data' in rejected && rejected.data != null) ||
    !('errors' in rejected) ||
    !Array.isArray(rejected.errors) ||
    rejected.errors.length === 0 ||
    !rejected.errors.every((error: unknown) => {
      if (
        !error ||
        typeof error !== 'object' ||
        !('message' in error) ||
        typeof error.message !== 'string'
      )
        return false;
      if (
        'path' in error &&
        error.path != null &&
        (!Array.isArray(error.path) || error.path.length > 0)
      )
        return false;
      return (
        error.message.includes('Unknown field "setTaskProperty"') ||
        error.message.includes('Cannot query field "setTaskProperty"')
      );
    })
  )
    return;

  if (!('query' in payload) || typeof payload.query !== 'string') return;
  try {
    const operation = getOperationAST(parse(payload.query));
    const fields = operation?.selectionSet.selections.filter(
      (field) => field.kind !== Kind.FIELD || field.name.value !== '__typename'
    );
    const root = fields?.[0];
    if (
      operation?.operation !== 'mutation' ||
      fields?.length !== 1 ||
      root?.kind !== Kind.FIELD ||
      root.name.value !== 'setTaskProperty' ||
      root.alias
    )
      return;
  } catch {
    return;
  }
  const legacy = await send({
    ...init,
    body: JSON.stringify({
      ...payload,
      operationName: 'SetEntityProperty',
      query: stringifyDocument(SetEntityPropertyDocument),
    }),
  });
  let result: unknown;
  try {
    result = await legacy.clone().json();
  } catch {
    return legacy;
  }
  if (!result || typeof result !== 'object' || !('data' in result))
    return legacy;
  const data = result.data;
  if (!data || typeof data !== 'object' || !('setEntityProperty' in data))
    return legacy;
  const headers = new Headers(legacy.headers);
  headers.delete('content-length');
  headers.delete('content-encoding');
  return new Response(
    JSON.stringify({
      ...result,
      data: {
        setTaskProperty: {
          property: data.setEntityProperty,
          tasks: [],
          effectsComplete: false,
        },
      },
    }),
    { status: legacy.status, statusText: legacy.statusText, headers }
  );
}
