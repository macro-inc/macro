/**
 * How a script reaches the agent's one browser session. A script runs in a
 * process of its own, so the session (and the refs of its snapshots) lives
 * in the agent's process, which serves its steps on the relay at
 * `/local/browser/step`, behind the relay's capability. The script's
 * process sends each step there with its span's traceparent, so the
 * agent's `browser.step` span joins the script's trace.
 */
import { z } from 'zod';
import type {
  SecretLookupItem,
  SecretTarget,
  StoredSecret,
} from '../../contracts.ts';
import { CredentialUse, ItemKind, SecretFieldSchema } from '../secrets/wire.ts';
import type { AriaRole, Step, Stepped } from './browse.ts';
import type { FillSecret, Saved, SaveToVault } from './context.ts';
import { executed, targeted } from './fast/candidates.ts';
import type { Observed } from './fast/observe.ts';

/** The name the agent's process serves its browser under (`/local/browser`). */
export const routeName = 'browser';
const stepPath = 'step';
const savePath = 'save';
const fillSecretPath = 'fill-secret';
export const traceparentHeader = 'traceparent';

const RoleSchema = z.custom<AriaRole>((value) => typeof value === 'string');

const TargetSchema = z.union([
  z.object({ ref: z.string() }).strict(),
  z
    .object({
      role: RoleSchema,
      name: z.string().optional(),
      exact: z.boolean().optional(),
    })
    .strict(),
  z.object({ text: z.string(), exact: z.boolean().optional() }).strict(),
  z.object({ label: z.string() }).strict(),
  z.object({ placeholder: z.string() }).strict(),
  z.object({ selector: z.string() }).strict(),
]);

/** A step's clearance for a dangerous control (`danger.ts`). */
const clearance = {
  approval: z.string().min(1).optional(),
  mandate: z
    .object({ kind: z.literal('sign_up'), host: z.string().min(1) })
    .optional(),
};

export const StepSchema: z.ZodType<Step> = z.discriminatedUnion('kind', [
  z.object({ kind: z.literal('open'), url: z.string() }),
  z.object({ kind: z.literal('snapshot') }),
  z.object({
    kind: z.literal('click'),
    target: TargetSchema,
    double: z.boolean().optional(),
    ...clearance,
  }),
  z.object({ kind: z.literal('fill'), target: TargetSchema, text: z.string() }),
  z.object({ kind: z.literal('type'), target: TargetSchema, text: z.string() }),
  z.object({ kind: z.literal('paste'), target: TargetSchema }),
  z.object({
    kind: z.literal('select'),
    target: TargetSchema,
    values: z.array(z.string()),
  }),
  z.object({
    kind: z.literal('check'),
    target: TargetSchema,
    checked: z.boolean(),
    ...clearance,
  }),
  z.object({ kind: z.literal('hover'), target: TargetSchema }),
  z.object({
    kind: z.literal('press'),
    key: z.string(),
    target: TargetSchema.optional(),
    ...clearance,
  }),
  z.object({
    kind: z.literal('upload'),
    target: TargetSchema,
    paths: z.array(z.string()),
  }),
  z.object({
    kind: z.literal('dialog'),
    accept: z.boolean(),
    text: z.string().optional(),
  }),
  z.object({
    kind: z.literal('wait'),
    text: z.string().optional(),
    ms: z.number().min(0).max(60_000).optional(),
  }),
  z.object({ kind: z.literal('back') }),
  z.object({ kind: z.literal('tabs') }),
  z.object({ kind: z.literal('switchTab'), index: z.number().int() }),
  z.object({ kind: z.literal('read'), target: TargetSchema.optional() }),
  z.object({
    kind: z.literal('screenshot'),
    path: z.string(),
    area: z
      .discriminatedUnion('kind', [
        z.object({ kind: z.literal('page'), fullPage: z.boolean().optional() }),
        z.object({
          kind: z.literal('region'),
          x: z.number(),
          y: z.number(),
          width: z.number(),
          height: z.number(),
        }),
        z.object({ kind: z.literal('screen') }),
      ])
      .optional(),
    element: TargetSchema.optional(),
  }),
  z.object({ kind: z.literal('fullscreen') }),
  z.object({ kind: z.literal('page'), ...clearance }),
  z.object({ kind: z.literal('observe') }),
  z.object({
    kind: z.literal('act'),
    act: z
      .object({
        operation: z.enum(executed),
        ref: z.string().optional(),
        text: z.string().max(2_000).optional(),
        keys: z.boolean().optional(),
        option: z.string().optional(),
        expect: z
          .object({ url: z.string(), role: z.string(), name: z.string() })
          .optional(),
      })
      .strict(),
    ...clearance,
  }),
]);

const ControlSchema = z.object({
  ref: z.string(),
  role: z.string(),
  name: z.string(),
  value: z.string(),
  states: z.array(z.string()),
  operations: z.array(z.enum(targeted)),
  options: z.array(z.string()),
});

const ObservedSchema: z.ZodType<Observed> = z.object({
  url: z.string(),
  title: z.string(),
  viewport: z.object({ width: z.number(), height: z.number() }),
  controls: z.array(ControlSchema),
  text: z.string(),
  secrets: z.array(z.string()),
  codes: z.array(z.string()),
  emails: z.array(z.string()),
  challenge: z.boolean(),
  fingerprint: z.string(),
});

const DialogSchema = z.object({
  type: z.string(),
  message: z.string(),
  defaultValue: z.string(),
});

const SteppedSchema: z.ZodType<Stepped> = z.object({
  url: z.string(),
  title: z.string(),
  events: z.string().optional(),
  dialog: DialogSchema.optional(),
  snapshot: z.string().optional(),
  fullSnapshot: z.string().optional(),
  text: z.string().optional(),
  tabs: z
    .array(
      z.object({
        index: z.number(),
        url: z.string(),
        title: z.string(),
        current: z.boolean(),
      })
    )
    .optional(),
  path: z.string().optional(),
  shot: z
    .object({
      width: z.number(),
      height: z.number(),
      bytes: z.number(),
      masked: z.number(),
    })
    .optional(),
  attach: z.object({ endpoint: z.string(), targetId: z.string() }).optional(),
  observed: ObservedSchema.optional(),
});

const AnswerSchema = z.union([
  z.object({ ok: z.literal(true), stepped: SteppedSchema }),
  z.object({ ok: z.literal(false), error: z.string() }),
]);

const SecretTargetSchema: z.ZodType<SecretTarget> = z.union([
  z.object({
    teamId: z.string(),
    itemId: z.string(),
    name: z.string(),
    kind: ItemKind,
    version: z.number().int().optional(),
  }),
  z.object({
    name: z.string(),
    kind: z.enum(['login', 'api']),
    url: z.string().optional(),
    use: CredentialUse.optional(),
  }),
]);

export const SaveSchema: z.ZodType<SaveToVault> = z.object({
  ref: z.string(),
  item: SecretTargetSchema,
  field: SecretFieldSchema,
});

const SecretLookupItemSchema: z.ZodType<SecretLookupItem> = z.object({
  teamId: z.string(),
  itemId: z.string(),
  name: z.string(),
  kind: ItemKind,
  version: z.number().int().optional(),
});

export const FillSecretSchema: z.ZodType<FillSecret> = z.union([
  z.object({
    target: TargetSchema,
    item: SecretLookupItemSchema,
    field: SecretFieldSchema,
  }),
  z.object({
    target: TargetSchema,
    item: SecretLookupItemSchema,
    code: z.literal(true),
  }),
]);

const StoredSchema: z.ZodType<StoredSecret> = z.object({
  teamId: z.string(),
  itemId: z.string(),
  name: z.string(),
  kind: ItemKind,
  version: z.number().int(),
  credentialUse: CredentialUse.nullable(),
});

const SavedAnswerSchema = z.union([
  z.object({
    ok: z.literal(true),
    saved: z.object({ item: StoredSchema, version: z.number().int() }),
  }),
  z.object({ ok: z.literal(false), error: z.string() }),
]);

const json = (status: number, body: unknown): Response =>
  Response.json(body, { status });

/**
 * The agent's side: serves `/local/browser/step`. `run` is the guarded step
 * (driver check, span) on the agent's session; what it refuses or fails
 * with goes back as the script's error.
 */
export const bridgeHandler =
  (
    run: (action: Step, parent?: string) => Promise<Stepped>,
    save?: (input: SaveToVault, parent?: string) => Promise<Saved>,
    fillSecret?: (input: FillSecret, parent?: string) => Promise<Stepped>
  ) =>
  async (request: Request): Promise<Response> => {
    const path = new URL(request.url).pathname.split('/').slice(3).join('/');
    if (path === savePath && save !== undefined)
      return saveRoute(request, save);
    if (path === fillSecretPath && fillSecret !== undefined)
      return fillSecretRoute(request, fillSecret);
    if (path !== stepPath)
      return json(404, { ok: false, error: 'no such browser route' });
    if (request.method !== 'POST')
      return json(405, { ok: false, error: 'a browser step takes POST' });
    const body: unknown = await request.json().catch(() => undefined);
    const parsed = StepSchema.safeParse(body);
    if (!parsed.success)
      return json(400, {
        ok: false,
        error: `not a browser step: ${parsed.error.message}`,
      });
    const parent = request.headers.get(traceparentHeader) ?? undefined;
    try {
      return json(200, { ok: true, stepped: await run(parsed.data, parent) });
    } catch (error) {
      return json(200, {
        ok: false,
        error: error instanceof Error ? error.message : String(error),
      });
    }
  };

/**
 * `/local/browser/fill-secret`: discloses a vault secret in the agent's
 * process and injects it directly into the target field. The answer is the
 * resulting page snapshot; the secret value never reaches the script.
 */
const fillSecretRoute = async (
  request: Request,
  fillSecret: (input: FillSecret, parent?: string) => Promise<Stepped>
): Promise<Response> => {
  if (request.method !== 'POST')
    return json(405, { ok: false, error: 'filling a secret takes POST' });
  const body: unknown = await request.json().catch(() => undefined);
  const parsed = FillSecretSchema.safeParse(body);
  if (!parsed.success)
    return json(400, {
      ok: false,
      error: `not a secret fill: ${parsed.error.message}`,
    });
  const parent = request.headers.get(traceparentHeader) ?? undefined;
  try {
    return json(200, {
      ok: true,
      stepped: await fillSecret(parsed.data, parent),
    });
  } catch (error) {
    return json(200, {
      ok: false,
      error: error instanceof Error ? error.message : String(error),
    });
  }
};

/** The script's side of filling a secret: asks the agent's process to disclose and inject it. */
export const fillSecretClient =
  ({
    relay,
    keyHeader,
    send,
  }: {
    readonly relay: () => Promise<{
      readonly url: string;
      readonly token: string;
    }>;
    readonly keyHeader: string;
    readonly send: (request: Request) => Promise<Response>;
  }) =>
  async (input: FillSecret, parent?: string): Promise<Stepped> => {
    const { url, token } = await relay();
    const response = await send(
      new Request(`${url}/local/${routeName}/${fillSecretPath}`, {
        method: 'POST',
        headers: {
          'content-type': 'application/json',
          [keyHeader]: token,
          ...(parent === undefined ? {} : { [traceparentHeader]: parent }),
        },
        body: JSON.stringify(input),
      })
    );
    const answer = AnswerSchema.safeParse(
      await response.json().catch(() => undefined)
    );
    if (!answer.success)
      throw new Error(
        `your browser's session didn't answer (HTTP ${response.status})`
      );
    if (!answer.data.ok) throw new Error(answer.data.error);
    return answer.data.stepped;
  };

/**
 * `/local/browser/save`: reads a field in the agent's process and stores it
 * in the vault. The answer is the stored item; the value never comes back.
 */
const saveRoute = async (
  request: Request,
  save: (input: SaveToVault, parent?: string) => Promise<Saved>
): Promise<Response> => {
  if (request.method !== 'POST')
    return json(405, { ok: false, error: 'saving takes POST' });
  const body: unknown = await request.json().catch(() => undefined);
  const parsed = SaveSchema.safeParse(body);
  if (!parsed.success)
    return json(400, {
      ok: false,
      error: `not something to save: ${parsed.error.message}`,
    });
  const parent = request.headers.get(traceparentHeader) ?? undefined;
  try {
    return json(200, { ok: true, saved: await save(parsed.data, parent) });
  } catch (error) {
    return json(200, {
      ok: false,
      error: error instanceof Error ? error.message : String(error),
    });
  }
};

/** The script's side of saving: asks the agent's process to store a field it reads itself. */
export const saveClient =
  ({
    relay,
    keyHeader,
    send,
  }: {
    readonly relay: () => Promise<{
      readonly url: string;
      readonly token: string;
    }>;
    readonly keyHeader: string;
    readonly send: (request: Request) => Promise<Response>;
  }) =>
  async (input: SaveToVault, parent?: string): Promise<Saved> => {
    const { url, token } = await relay();
    const response = await send(
      new Request(`${url}/local/${routeName}/${savePath}`, {
        method: 'POST',
        headers: {
          'content-type': 'application/json',
          [keyHeader]: token,
          ...(parent === undefined ? {} : { [traceparentHeader]: parent }),
        },
        body: JSON.stringify(input),
      })
    );
    const answer = SavedAnswerSchema.safeParse(
      await response.json().catch(() => undefined)
    );
    if (!answer.success)
      throw new Error(
        `your browser's session didn't answer (HTTP ${response.status})`
      );
    if (!answer.data.ok) throw new Error(answer.data.error);
    return answer.data.saved;
  };

/** The script's side: sends a step to the agent's session over the relay. */
export const bridgeClient =
  ({
    relay,
    keyHeader,
    send,
  }: {
    readonly relay: () => Promise<{
      readonly url: string;
      readonly token: string;
    }>;
    /** The header the relay's capability travels in. */
    readonly keyHeader: string;
    readonly send: (request: Request) => Promise<Response>;
  }) =>
  async (action: Step, parent?: string): Promise<Stepped> => {
    const { url, token } = await relay();
    const response = await send(
      new Request(`${url}/local/${routeName}/${stepPath}`, {
        method: 'POST',
        headers: {
          'content-type': 'application/json',
          [keyHeader]: token,
          ...(parent === undefined ? {} : { [traceparentHeader]: parent }),
        },
        body: JSON.stringify(action),
      })
    );
    const answer = AnswerSchema.safeParse(
      await response.json().catch(() => undefined)
    );
    if (!answer.success)
      throw new Error(
        `your browser's session didn't answer (HTTP ${response.status})`
      );
    if (!answer.data.ok) throw new Error(answer.data.error);
    return answer.data.stepped;
  };
