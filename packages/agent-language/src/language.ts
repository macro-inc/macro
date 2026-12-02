/**
 * The fixed vocabulary of the language (RULES.md D1, B1, B2): banned names,
 * builtins, and data methods. Shared by the acceptor, the analyzer and the
 * config check.
 */

import { type Program, parse } from 'acorn';

/** D1: names banned as a static member, object key, or literal computed key. */
export const BANNED_NAMES: ReadonlySet<string> = new Set([
  'constructor',
  'prototype',
  '__proto__',
  '__defineGetter__',
  '__defineSetter__',
  '__lookupGetter__',
  '__lookupSetter__',
  'caller',
  'callee',
  'arguments',
  'call',
  'apply',
  'bind',
  'then',
  'catch',
  'finally',
  'toString',
  'valueOf',
  'toJSON',
]);

/** B1: builtin objects and the members of each that may be called. */
export const BUILTIN_MEMBERS: ReadonlyMap<
  string,
  ReadonlySet<string>
> = new Map([
  ['Promise', new Set(['all'])],
  ['JSON', new Set(['stringify', 'parse'])],
  ['Object', new Set(['keys', 'values', 'entries'])],
  ['Array', new Set(['isArray'])],
  ['Math', new Set(['min', 'max', 'floor', 'ceil', 'round', 'abs'])],
  ['Date', new Set(['now'])],
]);

/** B1: builtins called directly by name. */
export const BUILTIN_FUNCTIONS: ReadonlySet<string> = new Set([
  'String',
  'Number',
  'Boolean',
]);

/** Every builtin name; none of them can be rebound (S2). */
export const BUILTIN_NAMES: ReadonlySet<string> = new Set([
  ...BUILTIN_MEMBERS.keys(),
  ...BUILTIN_FUNCTIONS,
  'undefined',
]);

/** B2: data methods that take an inline arrow as their first argument. */
export const CALLBACK_METHODS: ReadonlySet<string> = new Set([
  'map',
  'filter',
  'find',
  'findIndex',
  'some',
  'every',
  'flatMap',
  'reduce',
  'sort',
  'forEach',
]);

/** B2: data methods that take no callback. */
export const PLAIN_DATA_METHODS: ReadonlySet<string> = new Set([
  'at',
  'concat',
  'includes',
  'indexOf',
  'slice',
  'split',
  'trim',
  'trimStart',
  'trimEnd',
  'toLowerCase',
  'toUpperCase',
  'startsWith',
  'endsWith',
  'replaceAll',
  'padStart',
  'padEnd',
  'repeat',
  'join',
  'push',
  'flat',
  'reverse',
  'toISOString',
  'getTime',
]);

/** The rule ids diagnostics carry: `parse`, `G` (outside the grammar), or a RULES.md id. */
export type Rule = string;

/** 1-based line and column. */
export type Location = { line: number; column: number };

export type Diagnostic = { rule: Rule; message: string } & Location;

/** Thrown to stop at the first violation; the public API returns it as data. */
export class Violation extends Error {
  constructor(
    readonly rule: Rule,
    message: string,
    readonly location: Location
  ) {
    super(message);
  }

  toDiagnostic(): Diagnostic {
    return { rule: this.rule, message: this.message, ...this.location };
  }
}

/** acorn's options: a module (no HTML comments, strict mode), with top-level return and await. */
export function parseProgram(source: string): Program {
  return parse(source, {
    ecmaVersion: 2024,
    sourceType: 'module',
    allowReturnOutsideFunction: true,
    allowAwaitOutsideFunction: true,
    allowHashBang: false,
    locations: true,
  });
}

export function locationOf(node: {
  loc?: { start: { line: number; column: number } } | null;
}): Location {
  const start = node.loc?.start;
  return start
    ? { line: start.line, column: start.column + 1 }
    : { line: 1, column: 1 };
}
