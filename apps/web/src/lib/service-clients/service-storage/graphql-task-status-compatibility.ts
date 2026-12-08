import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { stringifyDocument } from '@urql/core';
import { getOperationAST, Kind, parse } from 'graphql';
import { SetEntityPropertyDocument } from './graphql/generated/graphql';

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/** Refuse aliases, conditional writes, or a different argument binding. */
function isTaskPropertyCommand(query: string): boolean {
  const operation = getOperationAST(parse(query));
  if (operation?.operation !== 'mutation' || operation.directives?.length)
    return false;
  const fields = operation.selectionSet.selections.filter(
    (field) => field.kind !== Kind.FIELD || field.name.value !== '__typename'
  );
  const [root] = fields;
  if (
    fields.length !== 1 ||
    root?.kind !== Kind.FIELD ||
    root.name.value !== 'setTaskProperty' ||
    root.alias ||
    root.directives?.length
  )
    return false;
  const [argument] = root.arguments ?? [];
  return (
    root.arguments?.length === 1 &&
    argument?.name.value === 'input' &&
    argument.value.kind === Kind.VARIABLE &&
    argument.value.name.value === 'input'
  );
}
/** Validate one Status command before replacing its transport document. */
function legacyStatusRequest(init: RequestInit): RequestInit | undefined {
  if (typeof init.body !== 'string' || !init.body.includes('SetTaskProperty'))
    return;
  try {
    const payload: unknown = JSON.parse(init.body);
    if (
      !isRecord(payload) ||
      !isRecord(payload.variables) ||
      !isRecord(payload.variables.input)
    )
      return;
    const input = payload.variables.input;
    if (
      input.propertyDefinitionId !== SYSTEM_PROPERTY_IDS.STATUS ||
      input.addIds != null ||
      input.removeIds != null
    )
      return;
    if (
      typeof payload.query !== 'string' ||
      !isTaskPropertyCommand(payload.query)
    )
      return;
    return {
      ...init,
      body: JSON.stringify({
        ...payload,
        operationName: 'SetEntityProperty',
        query: stringifyDocument(SetEntityPropertyDocument),
      }),
    };
  } catch {
    return;
  }
}

/** A validation refusal proves that no resolver executed, so one retry is safe. */
async function rejectsTaskPropertyField(response: Response): Promise<boolean> {
  if (response.status !== 200 && response.status !== 400) return false;
  try {
    const text = await response.clone().text();
    if (!text.includes('Unknown field') && !text.includes('Cannot query field'))
      return false;
    const payload: unknown = JSON.parse(text);
    if (
      !isRecord(payload) ||
      payload.data != null ||
      !Array.isArray(payload.errors) ||
      payload.errors.length === 0
    )
      return false;
    return payload.errors.every(
      (error: unknown) =>
        isRecord(error) &&
        typeof error.message === 'string' &&
        (error.path == null ||
          (Array.isArray(error.path) && error.path.length === 0)) &&
        (error.message.includes('Unknown field "setTaskProperty"') ||
          error.message.includes('Cannot query field "setTaskProperty"'))
    );
  } catch {
    return false;
  }
}

/** Retry before browser/native queue settlement, without relying on a live caller. */
export async function retryLegacyTaskStatus(
  init: RequestInit,
  response: Response,
  send: (init: RequestInit) => Promise<Response>
): Promise<Response | undefined> {
  const request = legacyStatusRequest(init);
  if (!request || !(await rejectsTaskPropertyField(response))) return;
  const legacy = await send(request);
  let result: unknown;
  try {
    result = await legacy.clone().json();
  } catch {
    return legacy;
  }
  if (
    !isRecord(result) ||
    !isRecord(result.data) ||
    !('setEntityProperty' in result.data)
  )
    return legacy;
  const headers = new Headers(legacy.headers);
  headers.delete('content-length');
  headers.delete('content-encoding');
  return new Response(
    JSON.stringify({
      ...result,
      data: {
        setTaskProperty: {
          property: result.data.setEntityProperty,
          tasks: [],
          effectsComplete: false,
        },
      },
    }),
    { status: legacy.status, statusText: legacy.statusText, headers }
  );
}
