/**
 * The namespace config: which namespaces exist under the root, which handle
 * types exist, and for every method what it returns. RULES.md T9 says what
 * the config promises and what `parseConfig` refuses.
 */

import { readFileSync } from 'node:fs';
import { BANNED_NAMES, BUILTIN_NAMES } from './language';

/** What a method's result is, once awaited (or directly, for a sync one). */
export type Returns =
  | 'data'
  | 'mixed'
  | { handle: string }
  | { handles: string };

export type MethodSpec = { returns: Returns; sync?: boolean };

export type NamespaceSpec = {
  methods?: Record<string, MethodSpec>;
  namespaces?: Record<string, NamespaceSpec>;
};

export type HandleSpec = {
  extends?: string;
  props?: string[];
  methods?: Record<string, MethodSpec>;
};

export type NamespaceConfig = {
  root: string;
  namespaces: Record<string, NamespaceSpec>;
  handles: Record<string, HandleSpec>;
};

export class ConfigError extends Error {
  override name = 'ConfigError';
}

const IDENT = /^[A-Za-z_$][A-Za-z0-9_$]*$/;

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function checkName(name: string, where: string): void {
  if (!IDENT.test(name))
    throw new ConfigError(`${where}: "${name}" is not a plain identifier`);
  if (BANNED_NAMES.has(name))
    throw new ConfigError(`${where}: "${name}" is a banned name (D1)`);
}

function parseReturns(value: unknown, where: string): Returns {
  if (value === 'data' || value === 'mixed') return value;
  if (isRecord(value)) {
    const keys = Object.keys(value);
    if (keys.length === 1 && typeof value.handle === 'string')
      return { handle: value.handle };
    if (keys.length === 1 && typeof value.handles === 'string')
      return { handles: value.handles };
  }
  throw new ConfigError(
    `${where}: returns must be "data", "mixed", { "handle": T } or { "handles": T }`
  );
}

function parseMethods(
  value: unknown,
  where: string
): Record<string, MethodSpec> {
  if (value === undefined) return {};
  if (!isRecord(value))
    throw new ConfigError(`${where}: methods must be an object`);
  const methods: Record<string, MethodSpec> = {};
  for (const [name, spec] of Object.entries(value)) {
    checkName(name, where);
    if (!isRecord(spec))
      throw new ConfigError(`${where}.${name}: must be an object`);
    for (const key of Object.keys(spec))
      if (key !== 'returns' && key !== 'sync')
        throw new ConfigError(`${where}.${name}: unknown key "${key}"`);
    if (spec.sync !== undefined && typeof spec.sync !== 'boolean')
      throw new ConfigError(`${where}.${name}: sync must be a boolean`);
    methods[name] = {
      returns: parseReturns(spec.returns, `${where}.${name}`),
      sync: spec.sync === true,
    };
  }
  return methods;
}

function parseNamespace(value: unknown, where: string): NamespaceSpec {
  if (!isRecord(value)) throw new ConfigError(`${where}: must be an object`);
  for (const key of Object.keys(value))
    if (key !== 'methods' && key !== 'namespaces')
      throw new ConfigError(`${where}: unknown key "${key}"`);
  const methods = parseMethods(value.methods, where);
  const namespaces = parseNamespaces(value.namespaces, where);
  for (const name of Object.keys(methods))
    if (name in namespaces)
      throw new ConfigError(
        `${where}: "${name}" is both a method and a namespace`
      );
  return { methods, namespaces };
}

function parseNamespaces(
  value: unknown,
  where: string
): Record<string, NamespaceSpec> {
  if (value === undefined) return {};
  if (!isRecord(value))
    throw new ConfigError(`${where}: namespaces must be an object`);
  const namespaces: Record<string, NamespaceSpec> = {};
  for (const [name, spec] of Object.entries(value)) {
    checkName(name, where);
    namespaces[name] = parseNamespace(spec, `${where}.${name}`);
  }
  return namespaces;
}

function parseHandle(value: unknown, where: string): HandleSpec {
  if (!isRecord(value)) throw new ConfigError(`${where}: must be an object`);
  for (const key of Object.keys(value))
    if (key !== 'extends' && key !== 'props' && key !== 'methods')
      throw new ConfigError(`${where}: unknown key "${key}"`);
  if (value.extends !== undefined && typeof value.extends !== 'string')
    throw new ConfigError(`${where}: extends must be a type name`);
  const props: string[] = [];
  if (value.props !== undefined) {
    if (!Array.isArray(value.props))
      throw new ConfigError(`${where}: props must be an array`);
    for (const prop of value.props) {
      if (typeof prop !== 'string')
        throw new ConfigError(`${where}: a prop must be a string`);
      checkName(prop, where);
      props.push(prop);
    }
  }
  const methods = parseMethods(value.methods, where);
  for (const prop of props)
    if (prop in methods)
      throw new ConfigError(`${where}: "${prop}" is both a prop and a method`);
  return { extends: value.extends, props, methods };
}

function returnedTypes(methods: Record<string, MethodSpec>): string[] {
  return Object.values(methods).flatMap(({ returns }) =>
    typeof returns === 'string'
      ? []
      : 'handle' in returns
        ? [returns.handle]
        : [returns.handles]
  );
}

function namespaceReturnedTypes(
  namespaces: Record<string, NamespaceSpec>
): string[] {
  return Object.values(namespaces).flatMap((ns) => [
    ...returnedTypes(ns.methods ?? {}),
    ...namespaceReturnedTypes(ns.namespaces ?? {}),
  ]);
}

/** Validate a parsed JSON value as a config (RULES.md T9), or throw `ConfigError`. */
export function parseConfig(value: unknown): NamespaceConfig {
  if (!isRecord(value)) throw new ConfigError('config: must be an object');
  for (const key of Object.keys(value))
    if (
      key !== 'root' &&
      key !== 'namespaces' &&
      key !== 'handles' &&
      key !== '$comment'
    )
      throw new ConfigError(`config: unknown key "${key}"`);
  if (typeof value.root !== 'string')
    throw new ConfigError('config: root must be a string');
  checkName(value.root, 'config.root');
  if (BUILTIN_NAMES.has(value.root))
    throw new ConfigError(`config.root: "${value.root}" is a builtin name`);
  const namespaces = parseNamespaces(value.namespaces, 'config');
  if (!isRecord(value.handles))
    throw new ConfigError('config: handles must be an object');
  const handles: Record<string, HandleSpec> = {};
  for (const [name, spec] of Object.entries(value.handles)) {
    checkName(name, 'config.handles');
    handles[name] = parseHandle(spec, `config.handles.${name}`);
  }
  for (const [name, spec] of Object.entries(handles)) {
    if (spec.extends !== undefined && !Object.hasOwn(handles, spec.extends))
      throw new ConfigError(
        `config.handles.${name}: extends unknown type "${spec.extends}"`
      );
    const seen = new Set<string>();
    for (
      let t: string | undefined = name;
      t !== undefined;
      t = handles[t]?.extends
    ) {
      if (seen.has(t))
        throw new ConfigError(`config.handles.${name}: extends cycles`);
      seen.add(t);
    }
  }
  const returned = [
    ...namespaceReturnedTypes(namespaces),
    ...Object.values(handles).flatMap((h) => returnedTypes(h.methods ?? {})),
  ];
  for (const t of returned)
    if (!Object.hasOwn(handles, t))
      throw new ConfigError(
        `config: a method returns unknown handle type "${t}"`
      );
  const config: NamespaceConfig = { root: value.root, namespaces, handles };
  // T9: no overrides. A `{ handle: "Document" }` result may be a `Task` at
  // runtime, so a name `Task` redeclares would run code the report names
  // `Document.<name>`.
  for (const [name, spec] of Object.entries(handles)) {
    const parent = spec.extends;
    if (parent === undefined) continue;
    for (const member of [
      ...Object.keys(spec.methods ?? {}),
      ...(spec.props ?? []),
    ])
      if (findMethod(config, parent, member) || hasProp(config, parent, member))
        throw new ConfigError(
          `config.handles.${name}: "${member}" is already declared on an ancestor; overrides are not allowed`
        );
  }
  return config;
}

export function loadConfig(path: string): NamespaceConfig {
  return parseConfig(JSON.parse(readFileSync(path, 'utf8')));
}

/** The type that declares `name` as a method on `type` or an ancestor. */
export function findMethod(
  config: NamespaceConfig,
  type: string,
  name: string
): { declaredOn: string; spec: MethodSpec } | undefined {
  for (
    let t: string | undefined = type;
    t !== undefined;
    t = config.handles[t]?.extends
  ) {
    const spec = config.handles[t]?.methods?.[name];
    if (
      spec !== undefined &&
      Object.hasOwn(config.handles[t]?.methods ?? {}, name)
    )
      return { declaredOn: t, spec };
  }
  return undefined;
}

export function hasProp(
  config: NamespaceConfig,
  type: string,
  name: string
): boolean {
  for (
    let t: string | undefined = type;
    t !== undefined;
    t = config.handles[t]?.extends
  )
    if (config.handles[t]?.props?.includes(name)) return true;
  return false;
}
