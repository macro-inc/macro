/** TypeDoc owns signatures, visibility, inherited members and wire type rendering. */
import { rm } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { join } from 'node:path';
import type * as TypeDoc from 'typedoc';
import type { PluginOptions } from 'typedoc-plugin-markdown';

/**
 * What an SDK declaration tells agents and nobody else, from two TSDoc block
 * tags the public reference omits: `@routing`, one "Use when …; not …"
 * sentence an agent decides on, and `@agent`, how that area of Macro works.
 */
export interface AgentNotes {
  /** The TypeDoc module the declaration lives in, e.g. `src/entities/databases/namespace`. */
  module: string;
  /** The declaration, e.g. `DatabaseNamespace`; the module itself for a module comment. */
  name: string;
  /** The `@routing` sentence, when the declaration has one. */
  routing?: string;
  /** The `@agent` guidance as Markdown, when the declaration has some. */
  guide?: string;
}

const AGENT_TAGS: readonly `@${string}`[] = ['@routing', '@agent'];

const FLAG_KEY_RE = /^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$/;

/**
 * The hint tags `packages/sdk-mcp` turns methods into MCP operations with,
 * also omitted from the public reference. `@readonly` is one of them too,
 * but TypeDoc consumes it itself (see `keepSourceReadonly`).
 */
const MCP_MODIFIER_TAGS: readonly `@${string}`[] = [
  '@write',
  '@send',
  '@destructive',
  '@openworld',
  '@idempotent',
];
/**
 * `@mcp-exclude` keeps a member off the MCP tool surface, `@agent-exclude` out
 * of agent permissions' kind table (`packages/sdk-mcp`); neither is public.
 */
const MCP_BLOCK_TAGS: readonly `@${string}`[] = [
  '@mcp-exclude',
  '@agent-exclude',
];

export async function renderSdkDocs(
  root: string,
  output: string
): Promise<AgentNotes[]> {
  // Load the plugin's peer TypeDoc so its reflection instanceof checks see the
  // same constructors.
  const plugin = createRequire(import.meta.url).resolve(
    'typedoc-plugin-markdown'
  );
  const {
    Application,
    Comment,
    Converter,
    OptionDefaults,
    ReflectionFlag,
    ReflectionKind,
  } = (await import(
    createRequire(plugin).resolve('typedoc')
  )) as typeof TypeDoc;

  const sdk = join(root, 'packages/sdk');
  const entryPoints = [
    ...new Bun.Glob('src/entities/**/*.ts').scanSync(sdk),
    ...new Bun.Glob('generated/*/types.gen.ts').scanSync(sdk),
    // Specta-generated review types the review handles are typed with.
    'generated/agent-reviews/index.ts',
    'src/macro.ts',
    'src/config.ts',
    'src/mentions.ts',
    'src/events/receiver.ts',
    'src/utils/lazy.ts',
    'src/utils/pagination.ts',
    'src/utils/unwrap.ts',
  ]
    .filter(
      (file) =>
        !/\.(test|spec)\.ts$/.test(file) && !file.includes('/__tests__/')
    )
    .sort()
    .map((file) => join(sdk, file));
  const options = {
    entryPoints,
    basePath: sdk,
    tsconfig: join(sdk, 'tsconfig.json'),
    plugin: ['typedoc-plugin-markdown'],
    blockTags: [
      ...OptionDefaults.blockTags,
      '@experimental',
      ...AGENT_TAGS,
      ...MCP_BLOCK_TAGS,
    ],
    modifierTags: [
      ...OptionDefaults.modifierTags.filter((tag) => tag !== '@experimental'),
      ...MCP_MODIFIER_TAGS,
    ],
    name: 'Macro SDK',
    readme: join(root, 'packages/sdk-docs/pages/home.md'),
    exclude: ['**/*.test.ts', '**/*.spec.ts', '**/__tests__/**'],
    excludePrivate: true,
    excludeProtected: true,
    excludeInternal: true,
    disableSources: true,
    excludeExternals: true,
    gitRevision: 'main',
    includeVersion: false,
    router: 'member',
    cleanOutputDir: true,
    hideBreadcrumbs: true,
    hidePageHeader: true,
    expandObjects: true,
    parametersFormat: 'table',
    interfacePropertiesFormat: 'table',
    classPropertiesFormat: 'table',
    typeAliasPropertiesFormat: 'table',
    typeDeclarationFormat: 'table',
    outputs: [
      { name: 'markdown', path: join(output, 'markdown') },
      { name: 'html', path: join(output, 'html'), options: { router: 'kind' } },
    ],
  } satisfies TypeDoc.TypeDocOptions & Partial<PluginOptions>;
  const app = await Application.bootstrapWithPlugins(options);
  const readonlyInSource = recordSourceReadonly(app, Converter);
  const project = await app.convert();
  if (!project) throw new Error('TypeDoc could not convert the public SDK.');
  const notes = takeAgentNotes(project, Comment, ReflectionKind);
  removeMcpTags(project);
  formatExperimentalTags(project, Comment);
  keepSourceReadonly(project, readonlyInSource, ReflectionFlag);
  // TypeDoc only warns when it cannot clear old output. Fail here so callers
  // never consume stale files left behind by a failed render.
  await rm(output, { recursive: true, force: true });
  await app.generateOutputs(project);
  if (app.logger.hasErrors()) throw new Error('TypeDoc generation failed.');
  return notes;
}

/** Remove the MCP hint tags from every comment. */
function removeMcpTags(project: TypeDoc.ProjectReflection) {
  for (const reflection of Object.values(project.reflections)) {
    const own = reflection.comment;
    if (!own) continue;
    for (const tag of MCP_MODIFIER_TAGS) own.modifierTags.delete(tag);
    own.blockTags = own.blockTags.filter(
      (block) => !MCP_BLOCK_TAGS.includes(block.tag)
    );
  }
}

/**
 * Validate and format `@experimental <feature-flag-name>` block tags so both
 * the public reference and code-mode documentation surface the flag key and
 * availability warning clearly.
 */
function formatExperimentalTags(
  project: TypeDoc.ProjectReflection,
  comment: typeof TypeDoc.Comment
) {
  for (const reflection of Object.values(project.reflections)) {
    const own = reflection.comment;
    if (!own) continue;
    const experimental = own.blockTags.filter(
      (block) => block.tag === '@experimental'
    );
    if (!experimental.length) continue;

    const flags: string[] = [];
    for (const block of experimental) {
      const raw = comment.combineDisplayParts(block.content).trim();
      if (!raw) {
        throw new Error(
          `${reflection.getFullName()}: @experimental tag requires a feature flag name`
        );
      }
      if (!FLAG_KEY_RE.test(raw)) {
        throw new Error(
          `${reflection.getFullName()}: @experimental tag must name a single kebab-case feature flag key, got ${JSON.stringify(raw)}`
        );
      }
      if (flags.includes(raw)) {
        throw new Error(
          `${reflection.getFullName()}: duplicate @experimental flag ${JSON.stringify(raw)}`
        );
      }
      flags.push(raw);
    }

    const parts: TypeDoc.CommentDisplayPart[] = [
      {
        kind: 'text',
        text:
          flags.length === 1
            ? 'Gated behind feature flag '
            : 'Gated behind feature flags ',
      },
    ];
    flags.forEach((flag, index) => {
      if (index > 0) parts.push({ kind: 'text', text: ', ' });
      parts.push({ kind: 'code', text: `\`${flag}\`` });
    });
    parts.push({
      kind: 'text',
      text: '. May not appear in the frontend or be generally available yet; use with caution.',
    });

    const first = experimental[0];
    if (!first) continue;
    first.content = parts;
    own.blockTags = own.blockTags.filter(
      (block) => block.tag !== '@experimental' || block === first
    );
  }
}

/**
 * Remember the declarations readonly in their source, before TypeDoc reads
 * comments: it turns a `@readonly` tag into the readonly flag, and the SDK
 * writes that tag only as agent permissions' read hint.
 */
function recordSourceReadonly(
  app: TypeDoc.Application,
  converter: typeof TypeDoc.Converter
): WeakSet<TypeDoc.Reflection> {
  const readonly = new WeakSet<TypeDoc.Reflection>();
  app.converter.on(
    converter.EVENT_CREATE_DECLARATION,
    (_context, reflection) => {
      if (reflection.flags.isReadonly) readonly.add(reflection);
    },
    // Before TypeDoc's comment plugin applies `@readonly`.
    Number.MAX_SAFE_INTEGER
  );
  return readonly;
}

/**
 * Clear the readonly flag a `@readonly` hint set, so methods, accessors and
 * function-valued properties read as their source declares them.
 */
function keepSourceReadonly(
  project: TypeDoc.ProjectReflection,
  readonlyInSource: WeakSet<TypeDoc.Reflection>,
  flags: typeof TypeDoc.ReflectionFlag
) {
  for (const reflection of Object.values(project.reflections)) {
    if (reflection.flags.isReadonly && !readonlyInSource.has(reflection))
      reflection.setFlag(flags.Readonly, false);
  }
}

/** Collect every `@routing` and `@agent` block and remove it from the outputs. */
function takeAgentNotes(
  project: TypeDoc.ProjectReflection,
  comment: typeof TypeDoc.Comment,
  kinds: typeof TypeDoc.ReflectionKind
): AgentNotes[] {
  const notes: AgentNotes[] = [];
  for (const reflection of Object.values(project.reflections)) {
    const own = reflection.comment;
    if (!own) continue;
    const text = (tag: string) => {
      const parts = own.blockTags
        .filter((block) => block.tag === tag)
        .map((block) => comment.combineDisplayParts(block.content).trim());
      return parts.length ? parts.join('\n\n') : undefined;
    };
    const routing = text('@routing');
    const guide = text('@agent');
    if (!routing && !guide) continue;
    own.blockTags = own.blockTags.filter(
      (block) => !AGENT_TAGS.includes(block.tag)
    );
    let module: TypeDoc.Reflection | undefined = reflection;
    while (module && !module.kindOf(kinds.Module)) module = module.parent;
    notes.push({
      module: module?.name ?? '',
      name: reflection.name,
      ...(routing ? { routing } : {}),
      ...(guide ? { guide } : {}),
    });
  }
  return notes.sort(
    (a, b) => a.module.localeCompare(b.module) || a.name.localeCompare(b.name)
  );
}
