/**
 * Model roles: code asks for a role, never a model. Each role names a model
 * and how hard it reasons, as data: the package's defaults (`roles.json`,
 * shipped with each release) under the teammate's own `config/models.json`,
 * which may replace any role. `brain` runs the wakes; `deep` takes over a job
 * whose runs keep failing; `quick` answers side questions; `vision` reads
 * screens; `decide` is Jev, the batched action picker.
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

const Decide = z.strictObject({
  model: z.literal(packageRoles.decide.model),
  thinking: z.literal('off'),
});

/** Calls still use the Claude SDK and its smaller set of effort levels. */
const Call = z.strictObject({
  model: Model.refine((model) => model.provider === 'anthropic', {
    message: "a call's brain currently needs an anthropic/ model",
  }),
  thinking: z.enum(['low', 'medium', 'high', 'max']),
});

export const Roles = z.strictObject({
  brain: RoleModel,
  quick: RoleModel,
  vision: RoleModel,
  deep: RoleModel,
  decide: Decide,
  call: Call,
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
export const resolveRoles = (override: unknown, source: string): Roles => {
  const parsed = Override.safeParse(override);
  if (!parsed.success)
    throw new Error(`${source} is not valid: ${parsed.error.message}`);
  return { ...Roles.parse(packageRoles), ...parsed.data };
};

export const roles = (override: string | undefined, file: string): Roles => {
  if (override === undefined) return resolveRoles({}, file);
  let value: unknown;
  try {
    value = JSON.parse(override);
  } catch (cause) {
    throw new Error(`${file} is not valid JSON`, { cause });
  }
  return resolveRoles(value, file);
};

/**
 * The role a wake runs on: `brain`, or `deep` for a job's run once enough of
 * its earlier runs failed.
 */
export const wakeRole = ({
  job,
  failedRuns,
}: {
  readonly job: boolean;
  readonly failedRuns: number;
}): 'brain' | 'deep' => (job && failedRuns >= 2 ? 'deep' : 'brain');
