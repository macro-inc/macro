/**
 * Model roles: code asks for a role, never a model. Each role names a model
 * and how hard it reasons, as data: the package's defaults (`roles.json`,
 * shipped with each release) under the teammate's own `config/models.json`,
 * which may replace any role. `brain` runs the wakes; `deep` takes over a job
 * whose runs keep failing; `quick` answers side questions; `vision` reads
 * screens; `decide` is Jev, the batched action picker; `call` is the model a
 * call's brain runs on while calls are still on Claude Code (Anthropic only).
 */
import { z } from 'zod';
import { type ModelChoice, modelChoice, thinkingLevels } from './pi/models.ts';
import packageRoles from './roles.json' with { type: 'json' };

/** The roles a model call can ask for. `decide` is not a Pi model. */
export const modelRoles = ['brain', 'quick', 'vision', 'deep'] as const;
export type ModelRole = (typeof modelRoles)[number];

const Model = z.string().transform((text, context): ModelChoice => {
  const chosen = modelChoice(text);
  if (chosen.kind === 'model') return chosen.model;
  context.addIssue({ code: 'custom', message: chosen.reason });
  return z.NEVER;
});

const RoleModel = z.strictObject({
  model: Model,
  /** How hard it reasons, in Pi's levels; a model without reasoning ignores it. */
  thinking: z.enum(thinkingLevels),
});
export type RoleModel = z.infer<typeof RoleModel>;

const Decide = z.strictObject({ model: z.literal('macro/jev') });

/** A call's brain is Claude Code until calls move to Pi, and Claude Code runs only Anthropic's models. */
const Call = z.strictObject({
  model: Model.refine((model) => model.provider === 'anthropic', {
    message:
      "a call's brain runs on Claude Code, which runs only anthropic/ models",
  }),
});

const Escalation = z.strictObject({
  /** A job's run goes to `deep` once this many of its earlier runs failed. */
  afterFailedRuns: z.number().int().positive(),
});

export const Roles = z.strictObject({
  brain: RoleModel,
  quick: RoleModel,
  vision: RoleModel,
  deep: RoleModel,
  decide: Decide,
  call: Call,
  escalation: Escalation,
});
export type Roles = z.infer<typeof Roles>;

/** A teammate's `config/models.json`: any role it replaces, whole. */
const Override = Roles.partial();

/** The file in a teammate's repository that replaces roles, beside its other `config/`. */
export const rolesOverrideFile = ['config', 'models.json'] as const;

/**
 * The roles: the package's, with the teammate's file over them. No file
 * means the package's. Throws, naming the file, if either is wrong.
 */
export const roles = (override: string | undefined, file: string): Roles => {
  const defaults = Roles.parse(packageRoles);
  if (override === undefined) return defaults;
  const parsed = Override.safeParse(JSON.parse(override));
  if (!parsed.success)
    throw new Error(`${file} is not valid: ${parsed.error.message}`);
  return { ...defaults, ...parsed.data };
};

/**
 * The role a wake runs on: the one its job asked for, else `brain`; and a
 * job's run on `brain` goes to `deep` once enough of its earlier runs failed.
 */
export const wakeRole = (
  { escalation }: Pick<Roles, 'escalation'>,
  run: {
    readonly job: boolean;
    readonly failedRuns: number;
    readonly asked?: ModelRole;
  }
): ModelRole => {
  const asked = run.asked ?? 'brain';
  return asked === 'brain' &&
    run.job &&
    run.failedRuns >= escalation.afterFailedRuns
    ? 'deep'
    : asked;
};
