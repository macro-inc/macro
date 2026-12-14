/**
 * Type-checking for the scripts an agent writes, and the `load` and
 * `signatures` a runtime needs, built on it.
 *
 * `checker` keeps one TypeScript language service for the life of the
 * process, so a script costs only its own check once the agent's code has
 * been read the first time. `loader` checks a script, with a second file
 * that holds its `main` to the agent's context, before writing and importing
 * it:
 *
 *     const check = checker({ typescript, config });
 *     simple({ systemPrompt, load: loader({ ... }), signatures: async (file, names) => check.signatures(file, names) })
 */
import { createHash } from 'node:crypto';
import { dirname, join } from 'node:path';
import type typescript from 'typescript';
import { z } from 'zod';
import type { Exported, Load } from '../../core/code.ts';

export type Checker = {
  /**
   * The type errors in these files, given as their text by path, or
   * undefined if there are none. They are checked as if they were on disk at
   * those paths, though they need not be.
   */
  readonly check: (
    files: Readonly<Record<string, string>>
  ) => string | undefined;
  /** The docs and signature of each of `names`, as the module at `file` exports them. */
  readonly signatures: (file: string, names: readonly string[]) => string;
};

/**
 * A checker using the compiler options of the tsconfig at `config`. Files
 * are read through `typescript.sys` as they are needed, and read again when
 * they change.
 */
export const checker = ({
  typescript: ts,
  config,
}: {
  /** The `typescript` module, injected. */
  readonly typescript: typeof typescript;
  /** The path of the tsconfig.json whose compiler options scripts are checked with. */
  readonly config: string;
}): Checker => {
  const directory = dirname(config);
  const read = ts.readConfigFile(config, ts.sys.readFile);
  if (read.error !== undefined)
    throw new Error(
      ts.flattenDiagnosticMessageText(read.error.messageText, '\n')
    );
  // Checking emits nothing and belongs to no project, whatever the config builds.
  const options: typescript.CompilerOptions = {
    ...ts.parseJsonConfigFileContent(read.config, ts.sys, directory).options,
    composite: false,
    incremental: false,
    emitDeclarationOnly: false,
    noEmit: true,
  };

  // Paths inside installed packages or the Nix store don't change during a
  // checker's life; caching their stat/read/realpath results avoids thousands
  // of redundant filesystem syscalls on every check.
  const isImmutablePath = (path: string): boolean =>
    path.includes('/node_modules/') ||
    path.includes('\\node_modules\\') ||
    path.startsWith('/nix/store/');

  const immutableVersions = new Map<string, string>();
  const immutableSnapshots = new Map<
    string,
    typescript.IScriptSnapshot | undefined
  >();
  const immutableExists = new Map<string, boolean>();
  const immutableRealpaths = new Map<string, string>();
  const mutableSnapshots = new Map<
    string,
    {
      readonly version: string;
      readonly snapshot: typescript.IScriptSnapshot | undefined;
    }
  >();

  const versionOfDisk = (file: string): string => {
    if (isImmutablePath(file)) {
      const cached = immutableVersions.get(file);
      if (cached !== undefined) return cached;
      const version = String(ts.sys.getModifiedTime?.(file)?.getTime() ?? 0);
      immutableVersions.set(file, version);
      return version;
    }
    return String(ts.sys.getModifiedTime?.(file)?.getTime() ?? 0);
  };

  const snapshotOfDisk = (
    file: string
  ): typescript.IScriptSnapshot | undefined => {
    if (isImmutablePath(file)) {
      if (immutableSnapshots.has(file)) return immutableSnapshots.get(file);
      const text = ts.sys.readFile(file);
      const snapshot =
        text === undefined ? undefined : ts.ScriptSnapshot.fromString(text);
      immutableSnapshots.set(file, snapshot);
      return snapshot;
    }
    const version = versionOfDisk(file);
    const cached = mutableSnapshots.get(file);
    if (cached !== undefined && cached.version === version)
      return cached.snapshot;
    const text = ts.sys.readFile(file);
    const snapshot =
      text === undefined ? undefined : ts.ScriptSnapshot.fromString(text);
    mutableSnapshots.set(file, { version, snapshot });
    return snapshot;
  };

  // The files being checked now: only these are roots, so the program is
  // them and whatever they import. Kept between calls so consecutive checks
  // reusing the same virtual filenames hit TypeScript's module resolution
  // and document caches.
  const roots = new Map<string, string | undefined>();
  const rootDirectories = new Set<string>();
  let generation = 0;

  const sysRealpath = ts.sys.realpath;
  const host: typescript.LanguageServiceHost = {
    getCompilationSettings: () => options,
    getCurrentDirectory: () => directory,
    getDefaultLibFileName: ts.getDefaultLibFilePath,
    getScriptFileNames: () => [...roots.keys()],
    getScriptVersion: (file) =>
      roots.get(file) === undefined
        ? versionOfDisk(file)
        : `checked-${generation}`,
    getScriptSnapshot: (file) => {
      const text = roots.get(file);
      return text === undefined
        ? snapshotOfDisk(file)
        : ts.ScriptSnapshot.fromString(text);
    },
    fileExists: (file) => {
      if (roots.has(file)) return true;
      if (!isImmutablePath(file)) return ts.sys.fileExists(file);
      const cached = immutableExists.get(file);
      if (cached !== undefined) return cached;
      const exists = ts.sys.fileExists(file);
      immutableExists.set(file, exists);
      return exists;
    },
    readFile: (file, encoding) =>
      roots.get(file) ?? ts.sys.readFile(file, encoding),
    readDirectory: ts.sys.readDirectory,
    // A file being checked may be in a directory that doesn't exist yet.
    directoryExists: (path) =>
      rootDirectories.has(path) || ts.sys.directoryExists(path),
    getDirectories: ts.sys.getDirectories,
    ...(sysRealpath === undefined
      ? {}
      : {
          realpath: (path: string) => {
            if (!isImmutablePath(path)) return sysRealpath(path);
            const cached = immutableRealpaths.get(path);
            if (cached !== undefined) return cached;
            const resolved = sysRealpath(path);
            immutableRealpaths.set(path, resolved);
            return resolved;
          },
        }),
  };
  const service = ts.createLanguageService(host, ts.createDocumentRegistry());

  const format: typescript.FormatDiagnosticsHost = {
    getCanonicalFileName: (file) => file,
    getCurrentDirectory: () => directory,
    getNewLine: () => '\n',
  };

  /** Makes `files` the program's roots for `use` (and until the next call replaces them). */
  const rooted = <Result>(
    files: Readonly<Record<string, string | undefined>>,
    use: () => Result
  ): Result => {
    generation += 1;
    roots.clear();
    rootDirectories.clear();
    for (const [file, text] of Object.entries(files)) {
      roots.set(file, text);
      rootDirectories.add(dirname(file));
    }
    return use();
  };

  /**
   * Whether a type, as a whole, is read off a value: `typeof x`,
   * `z.infer<typeof Schema>`, `ReturnType<typeof f>`. An alias of an object
   * type with a `typeof` somewhere inside still says what it is.
   */
  const fromValue = (node: typescript.TypeNode): boolean =>
    ts.isTypeQueryNode(node) ||
    (ts.isTypeReferenceNode(node) &&
      (node.typeArguments ?? []).some((argument) => fromValue(argument))) ||
    (ts.isIndexedAccessTypeNode(node) && fromValue(node.objectType));

  /**
   * Whether a written type says nothing until expanded: it is derived from a
   * value (`z.input<typeof Schema>`), or picks a member of an alias that is
   * (`Delivery['status']`, with `type Delivery = z.infer<typeof Delivery>`),
   * whose values a script must match. A bare alias's name, e.g. a context's,
   * says enough.
   */
  const opaque = (
    checks: typescript.TypeChecker,
    node: typescript.Node
  ): boolean => {
    if (ts.isTypeQueryNode(node)) return true;
    if (
      ts.isIndexedAccessTypeNode(node) &&
      ts.isTypeReferenceNode(node.objectType)
    ) {
      const named = checks.getSymbolAtLocation(node.objectType.typeName);
      const symbol =
        named !== undefined && (named.flags & ts.SymbolFlags.Alias) !== 0
          ? checks.getAliasedSymbol(named)
          : named;
      if (
        (symbol?.declarations ?? []).some(
          (declaration) =>
            ts.isTypeAliasDeclaration(declaration) &&
            fromValue(declaration.type)
        )
      )
        return true;
    }
    return (
      ts.forEachChild(node, (child) => opaque(checks, child) || undefined) ??
      false
    );
  };

  /** A type as its author wrote it, unless that says nothing until expanded. */
  const written = (
    checks: typescript.TypeChecker,
    node: typescript.TypeNode | undefined
  ): string | undefined =>
    node === undefined || opaque(checks, node) ? undefined : node.getText();

  /**
   * Whether a function's return type is written but says nothing as written.
   * Its expansion then mustn't be read beside the declaration, which would
   * print the written alias again.
   */
  const writtenOpaque = (
    checks: typescript.TypeChecker,
    call: typescript.Signature
  ): boolean =>
    call.declaration !== undefined &&
    !ts.isJSDocSignature(call.declaration) &&
    call.declaration.type !== undefined &&
    opaque(checks, call.declaration.type);

  /** A function's return type as its author wrote it, if they did and it says something. */
  const returns = (
    checks: typescript.TypeChecker,
    call: typescript.Signature
  ): string | undefined =>
    call.declaration !== undefined && !ts.isJSDocSignature(call.declaration)
      ? written(checks, call.declaration.type)
      : undefined;

  const signature = (
    checks: typescript.TypeChecker,
    symbol: typescript.Symbol,
    name: string
  ): string => {
    const declaration = symbol.valueDeclaration;
    const type =
      declaration === undefined
        ? checks.getTypeOfSymbol(symbol)
        : checks.getTypeOfSymbolAtLocation(symbol, declaration);
    const flags =
      ts.TypeFormatFlags.NoTruncation |
      ts.TypeFormatFlags.UseAliasDefinedOutsideCurrentScope;
    const [call] = type.getCallSignatures();
    const text =
      call === undefined
        ? `${name}: ${checks.typeToString(type, declaration, flags)}`
        : `${name}(${call.parameters
            .map((parameter) => {
              const declared = parameter.valueDeclaration;
              // A destructured parameter has no name of its own: show it as written.
              const shown =
                declared !== undefined && ts.isParameter(declared)
                  ? declared.name.getText()
                  : parameter.name;
              const optional =
                declared !== undefined &&
                ts.isParameter(declared) &&
                (declared.questionToken !== undefined ||
                  declared.initializer !== undefined)
                  ? '?'
                  : '';
              // The type as written says more than its expansion, e.g. `Context`,
              // unless it is derived from a value, e.g. `z.input<typeof Schema>`.
              const annotation =
                declared !== undefined && ts.isParameter(declared)
                  ? written(checks, declared.type)
                  : undefined;
              const of =
                declared === undefined
                  ? checks.getTypeOfSymbol(parameter)
                  : checks.getTypeOfSymbolAtLocation(parameter, declared);
              // An expansion read beside its declaration prints the written alias again.
              const beside =
                declared !== undefined &&
                ts.isParameter(declared) &&
                declared.type !== undefined &&
                annotation === undefined
                  ? undefined
                  : declared;
              return `${shown}${optional}: ${annotation ?? checks.typeToString(of, beside, flags)}`;
            })
            .join(
              ', '
            )}): ${returns(checks, call) ?? checks.typeToString(call.getReturnType(), writtenOpaque(checks, call) ? undefined : declaration, flags)}`;
    const docs = ts.displayPartsToString(
      symbol.getDocumentationComment(checks)
    );
    return docs === '' ? text : `/** ${docs} */\n${text}`;
  };

  return {
    check: (files) =>
      rooted(files, () => {
        const found = Object.keys(files).flatMap((file) => [
          ...service.getSyntacticDiagnostics(file),
          ...service.getSemanticDiagnostics(file),
        ]);
        return found.length === 0
          ? undefined
          : ts.formatDiagnostics(found, format).trimEnd();
      }),

    signatures: (file, names) =>
      rooted({ [file]: undefined }, () => {
        const program = service.getProgram();
        const source = program?.getSourceFile(file);
        if (program === undefined || source === undefined)
          return `(${file} could not be read)`;
        const checks = program.getTypeChecker();
        const module = checks.getSymbolAtLocation(source);
        const exported = new Map(
          (module === undefined ? [] : checks.getExportsOfModule(module)).map(
            (symbol) => [symbol.name, symbol] as const
          )
        );
        return names
          .map((name) => {
            const symbol = exported.get(name);
            if (symbol === undefined)
              return `${name}: (not exported by ${file})`;
            return signature(
              checks,
              symbol.flags & ts.SymbolFlags.Alias
                ? checks.getAliasedSymbol(symbol)
                : symbol,
              name
            );
          })
          .join('\n\n');
      }),
  };
};

/** A checker whose work is done somewhere else, e.g. another thread. */
export type RemoteChecker = {
  readonly check: (
    files: Readonly<Record<string, string>>
  ) => Promise<string | undefined>;
  readonly signatures: (
    file: string,
    names: readonly string[]
  ) => Promise<string>;
};

/**
 * The files a script is checked as: itself at `<directory>/<name>.ts`,
 * beside a second file that assigns its `main` to a function of `script`,
 * the agent's `Script` type, so a script whose `main` expects anything else
 * is rejected too.
 */
export const scriptFiles = ({
  directory,
  name,
  script,
  source,
}: {
  readonly directory: string;
  readonly name: string;
  readonly script: Exported;
  readonly source: string;
}): Readonly<Record<string, string>> => {
  const path = join(directory, `${name}.ts`);
  return {
    [path]: source,
    [join(directory, `${name}.main.ts`)]: [
      `import type { ${script.name} as Script } from ${JSON.stringify(script.file)};`,
      `import { main } from ${JSON.stringify(path)};`,
      'export const checked: (script: Script) => unknown = main;',
    ].join('\n'),
  };
};

/**
 * What a script's text hashes to. A process that checked a script hands
 * this to the one that runs it, which then runs that exact text unchecked.
 */
export const sourceHash = (source: string): string =>
  createHash('sha256').update(source).digest('hex');

type Checking = {
  /** Where scripts are written: inside the agent's repository, so they can import its packages. */
  readonly directory: string;
  /** The agent's `Script` type, which every script's `main` must accept. */
  readonly script: Exported;
  readonly check: (
    files: Readonly<Record<string, string>>
  ) => Promise<string | undefined>;
  /** A name no script has had before. */
  readonly id: () => string;
};

/**
 * A script's type errors, or undefined if it has none, checked as the
 * `loader` checks it, without writing or running it: so a process with a
 * warm checker can check a script another process will run.
 */
export const scriptCheck =
  ({ directory, script, check, id }: Checking) =>
  (source: string): Promise<string | undefined> =>
    check(scriptFiles({ directory, name: id(), script, source }));

/**
 * A `Load` that type-checks each script before running it (`scriptFiles`).
 * Only a script that passes is written, under a fresh name so the module
 * cache never hands back an old one, imported, and removed. A script whose
 * `sourceHash` is `checked` was checked already, and is loaded unchecked;
 * any other text is checked.
 */
export const loader =
  ({
    directory,
    script,
    check,
    id,
    checked,
    write,
    remove,
    load,
  }: Checking & {
    /** The `sourceHash` of a script another process checked. */
    readonly checked?: string;
    readonly write: (path: string, text: string) => Promise<void>;
    readonly remove: (path: string) => Promise<void>;
    /** Imports the module at a path. */
    readonly load: (path: string) => Promise<unknown>;
  }): Load =>
  async (source) => {
    const name = id();
    const path = join(directory, `${name}.ts`);
    const errors =
      checked !== undefined && sourceHash(source) === checked
        ? undefined
        : await check(scriptFiles({ directory, name, script, source }));
    if (errors !== undefined) return { kind: 'rejected', errors };
    await write(path, source);
    try {
      return { kind: 'loaded', module: await load(path) };
    } finally {
      await remove(path);
    }
  };

/** A request to a checker on another thread. */
export const CheckerRequest = z.discriminatedUnion('op', [
  z.object({
    op: z.literal('check'),
    id: z.number(),
    files: z.record(z.string(), z.string()),
  }),
  z.object({
    op: z.literal('signatures'),
    id: z.number(),
    file: z.string(),
    names: z.array(z.string()),
  }),
]);
export type CheckerRequest = z.infer<typeof CheckerRequest>;

/** What the checker's thread says: it is ready or couldn't start, or the answer to one request. */
export const CheckerMessage = z.discriminatedUnion('op', [
  z.object({ op: z.literal('ready') }),
  z.object({ op: z.literal('failed'), error: z.string() }),
  z.object({
    op: z.literal('answer'),
    id: z.number(),
    value: z.string().optional(),
  }),
  z.object({ op: z.literal('error'), id: z.number(), error: z.string() }),
]);
export type CheckerMessage = z.infer<typeof CheckerMessage>;

const messageOf = (error: unknown): string =>
  error instanceof Error ? error.message : String(error);

/**
 * The checker's side of a thread: makes the checker (reading TypeScript and
 * the config, the slow part), says it is ready or why it couldn't start,
 * then answers each request in turn. One request's failure answers only it.
 */
export const serveChecker = ({
  make,
  send,
  receive,
}: {
  readonly make: () => Checker | Promise<Checker>;
  readonly send: (message: CheckerMessage) => void;
  readonly receive: (handle: (message: unknown) => void) => void;
}): Promise<void> =>
  (async () => {
    let made: Checker;
    try {
      made = await make();
    } catch (error) {
      send({ op: 'failed', error: messageOf(error) });
      return;
    }
    receive((message) => {
      const request = CheckerRequest.safeParse(message);
      if (!request.success) return;
      const { id } = request.data;
      try {
        const value =
          request.data.op === 'check'
            ? made.check(request.data.files)
            : made.signatures(request.data.file, request.data.names);
        send({ op: 'answer', id, ...(value === undefined ? {} : { value }) });
      } catch (error) {
        send({ op: 'error', id, error: messageOf(error) });
      }
    });
    send({ op: 'ready' });
  })();

/**
 * The caller's side: a `RemoteChecker` whose work is done by `serveChecker`
 * on the other end, and `ready`, which settles once that checker is made or
 * couldn't be. When the other end dies (`died`), every request waiting, and
 * every later one, fails.
 */
export const checkerClient = ({
  send,
  receive,
  died,
}: {
  readonly send: (request: CheckerRequest) => void;
  readonly receive: (handle: (message: unknown) => void) => void;
  readonly died: (handle: (error: Error) => void) => void;
}): RemoteChecker & { readonly ready: Promise<void> } => {
  const waiting = new Map<
    number,
    {
      readonly resolve: (value: string | undefined) => void;
      readonly reject: (error: Error) => void;
    }
  >();
  let next = 1;
  let dead: Error | undefined;
  const { promise: ready, resolve, reject } = Promise.withResolvers<void>();
  const fail = (error: Error) => {
    dead ??= error;
    reject(error);
    for (const pending of waiting.values()) pending.reject(error);
    waiting.clear();
  };
  died(fail);
  receive((raw) => {
    const message = CheckerMessage.safeParse(raw);
    // Never dropped: the thread and this side disagree, so neither is trusted.
    if (!message.success)
      return fail(
        new Error(
          `the checker's thread sent what this side can't read: ${message.error.message}`
        )
      );
    const data = message.data;
    if (data.op === 'ready') return resolve();
    if (data.op === 'failed') return fail(new Error(data.error));
    const pending = waiting.get(data.id);
    if (pending === undefined) return;
    waiting.delete(data.id);
    if (data.op === 'answer') pending.resolve(data.value);
    else pending.reject(new Error(data.error));
  });
  const ask = (
    request: (id: number) => CheckerRequest
  ): Promise<string | undefined> => {
    if (dead !== undefined) return Promise.reject(dead);
    const id = next++;
    const { promise, resolve, reject } = Promise.withResolvers<
      string | undefined
    >();
    waiting.set(id, { resolve, reject });
    send(request(id));
    return promise;
  };
  return {
    ready,
    check: (files) => ask((id) => ({ op: 'check', id, files: { ...files } })),
    signatures: async (file, names) =>
      (await ask((id) => ({
        op: 'signatures',
        id,
        file,
        names: [...names],
      }))) ?? '',
  };
};
