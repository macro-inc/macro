/**
 * The public SDK as the TypeScript compiler reads it, and the rules both
 * generators share: which classes and members are public, how a method's
 * TSDoc tags give its hint class, how a class maps to its entity group, and
 * the paths from a handle or namespace to its sub-objects.
 *
 * `generate.ts` (the MCP operation catalog) and `kind-table.ts` (the SDK
 * kind table agent permissions are checked against) both read the SDK
 * through this module, so the two can't disagree on a method's name, group
 * or hint class.
 */

import { relative } from 'node:path';
import { fileURLToPath } from 'node:url';
import ts from 'typescript6';
import { entityDirectories } from '../../code-mode-sdk/scripts/catalog';
import type { HintClass, PathStep } from '../src/catalog';

export const sdkRoot = fileURLToPath(new URL('../../sdk/', import.meta.url));

/** Methods every handle has that operations don't wrap. */
export const SKIPPED_METHODS = new Set(['byId', 'toJSON']);

export const program = ts.createProgram([`${sdkRoot}src/macro.ts`], {
  strict: true,
  target: ts.ScriptTarget.ES2022,
  module: ts.ModuleKind.ESNext,
  moduleResolution: ts.ModuleResolutionKind.Bundler,
  skipLibCheck: true,
});
export const checker = program.getTypeChecker();

export function isSdkSource(file: ts.SourceFile) {
  return (
    file.fileName.startsWith(`${sdkRoot}src/`) &&
    !file.fileName.endsWith('.test.ts')
  );
}

export function classOf(type: ts.Type): ts.ClassDeclaration | undefined {
  const declaration = type.getSymbol()?.declarations?.[0];
  if (!declaration || !ts.isClassDeclaration(declaration)) return undefined;
  return isSdkSource(declaration.getSourceFile()) ? declaration : undefined;
}

export function className(declaration: ts.ClassDeclaration) {
  if (!declaration.name) throw new Error('anonymous SDK class');
  return declaration.name.text;
}

export function hasModifier(node: ts.Node, flag: ts.ModifierFlags) {
  return (ts.getCombinedModifierFlags(node as ts.Declaration) & flag) !== 0;
}

export function isPublicMember(member: ts.ClassElement) {
  if (
    hasModifier(member, ts.ModifierFlags.Private | ts.ModifierFlags.Protected)
  )
    return false;
  if (!member.name || ts.isComputedPropertyName(member.name)) return false;
  const name = member.name.getText();
  return !name.startsWith('_') && !name.startsWith('#');
}

/** The raw TSDoc block above a declaration, tags included. */
export function docText(node: ts.Node) {
  return ts
    .getJSDocCommentsAndTags(node)
    .map((doc) => doc.getText())
    .join('\n');
}

export function description(symbol: ts.Symbol | undefined) {
  if (!symbol) return '';
  return ts
    .displayPartsToString(symbol.getDocumentationComment(checker))
    .trim();
}

export function excludedReason(node: ts.Node) {
  return /@mcp-exclude\s+([^\n*]+)/.exec(docText(node))?.[1]?.trim();
}

/** The hint classes a declaration's TSDoc tags name; exactly one is valid. */
export function hintClasses(node: ts.Node): HintClass[] {
  const text = docText(node);
  return (
    [
      ['read', /@readonly\b/],
      ['write', /@write\b/],
      ['send', /@send\b/],
      ['delete', /@destructive\b/],
    ] as const
  )
    .filter(([, tag]) => tag.test(text))
    .map(([hint]) => hint);
}

export const sdkClasses = program
  .getSourceFiles()
  .filter(isSdkSource)
  .flatMap((file) => file.statements.filter(ts.isClassDeclaration))
  .sort((left, right) => className(left).localeCompare(className(right)));

export function staticById(declaration: ts.ClassDeclaration) {
  return declaration.members.find(
    (member): member is ts.MethodDeclaration =>
      ts.isMethodDeclaration(member) &&
      hasModifier(member, ts.ModifierFlags.Static) &&
      member.name.getText() === 'byId'
  );
}

/** The class `declaration` extends, when that is an SDK class. */
export function parentClass(
  declaration: ts.ClassDeclaration
): ts.ClassDeclaration | undefined {
  const base = declaration.heritageClauses?.find(
    (clause) => clause.token === ts.SyntaxKind.ExtendsKeyword
  )?.types[0];
  return base ? classOf(checker.getTypeAtLocation(base.expression)) : undefined;
}

/** Whether `declaration` extends `ancestor`, directly or through others. */
export function extendsClass(
  declaration: ts.ClassDeclaration,
  ancestor: ts.ClassDeclaration
): boolean {
  const parent = parentClass(declaration);
  if (!parent) return false;
  return parent === ancestor || extendsClass(parent, ancestor);
}

export function returnShape(method: ts.MethodDeclaration) {
  const signature = checker.getSignatureFromDeclaration(method);
  if (!signature) throw new Error(`no signature for ${method.name.getText()}`);
  const returned = checker.getReturnTypeOfSignature(signature);
  const awaited = checker.getAwaitedType(returned) ?? returned;
  const iterable = checker
    .getPropertiesOfType(returned)
    .some((property) => property.name.startsWith('__@asyncIterator'));
  const sync = checker.getAwaitedType(returned) === returned;
  return { returned: awaited, iterable, sync };
}

export function isSubObject(type: ts.Type) {
  const declaration = classOf(type);
  return (
    declaration !== undefined &&
    !staticById(declaration) &&
    publicMethods(declaration).length > 0
  );
}

export function publicMethods(declaration: ts.ClassDeclaration) {
  return declaration.members.filter(
    (member): member is ts.MethodDeclaration =>
      ts.isMethodDeclaration(member) &&
      !hasModifier(member, ts.ModifierFlags.Static) &&
      isPublicMember(member) &&
      !SKIPPED_METHODS.has(member.name.getText())
  );
}

/** A class's own methods, plus those of the abstract bases it extends. */
export function methodsOf(declaration: ts.ClassDeclaration) {
  const methods = new Map<string, ts.MethodDeclaration>();
  let current: ts.ClassDeclaration | undefined = declaration;
  while (current) {
    for (const method of publicMethods(current))
      if (!methods.has(method.name.getText()))
        methods.set(method.name.getText(), method);
    const parent = parentClass(current);
    current =
      parent && hasModifier(parent, ts.ModifierFlags.Abstract)
        ? parent
        : undefined;
  }
  return [...methods.values()];
}

/** Readonly properties and argument-free calls leading to sub-objects. */
export function stepsOf(declaration: ts.ClassDeclaration) {
  const steps: { step: PathStep; target: ts.ClassDeclaration }[] = [];
  for (const member of declaration.members) {
    if (!isPublicMember(member) || hasModifier(member, ts.ModifierFlags.Static))
      continue;
    // An excluded member (a method returning a new client) leads nowhere.
    if (excludedReason(member)) continue;
    if (
      ts.isPropertyDeclaration(member) &&
      hasModifier(member, ts.ModifierFlags.Readonly)
    ) {
      const type = checker.getTypeAtLocation(member);
      const target = classOf(type);
      if (target && isSubObject(type))
        steps.push({
          step: { name: member.name.getText(), call: false },
          target,
        });
    }
    if (ts.isMethodDeclaration(member) && member.parameters.length === 0) {
      const { returned, sync } = returnShape(member);
      const target = classOf(returned);
      if (sync && target && isSubObject(returned))
        steps.push({
          step: { name: member.name.getText(), call: true },
          target,
        });
    }
  }
  return steps;
}

export function lowerFirst(name: string) {
  return name.charAt(0).toLowerCase() + name.slice(1);
}

/**
 * Tool group names for entity directories whose own name says little to a
 * model or a reviewer, and for directories code mode doesn't route on that
 * still deserve a group of their own. Every other directory keeps its name.
 */
export const GROUP_NAMES: Readonly<Record<string, string>> = {
  'account-managers': 'account_managers',
  foreign: 'linked_items',
  harnesses: 'agent_hosts',
  messages: 'comments',
  'task-templates': 'tasks',
  'project-templates': 'projects',
  time: 'tasks',
};

/**
 * What the groups code mode folds into its `core` entity are for. Code mode
 * takes one `@routing` sentence per entity, so these live here, not in the
 * SDK's TSDoc.
 */
export const GROUP_ROUTING: Readonly<Record<string, string>> = {
  account_managers:
    "Use when asking an agent account to manage the user's account, or approving, declining, listing or revoking those grants; not sharing a single item.",
  comments:
    'Use when replying to, editing, resolving or deleting a comment or comment thread on a document, channel, call, CRM record or initiative; not posting a new channel message (`macro.channels`).',
};

export function groupOf(declaration: ts.ClassDeclaration) {
  const path = relative(`${sdkRoot}src`, declaration.getSourceFile().fileName);
  const [top, directory] = path.split('/');
  if (top !== 'entities' || !directory) return 'core';
  const named = GROUP_NAMES[directory];
  if (named) return named;
  // The same entities code mode routes on; the rest is shared plumbing.
  return entityDirectories.includes(directory)
    ? directory.replaceAll('-', '_')
    : 'core';
}

/** What each group is for: its entity's one `@routing` sentence. */
export function groupRouting(): Record<string, string> {
  const groups: Record<string, string> = {};
  for (const declaration of sdkClasses) {
    const routing = /@routing\s+([^@]*?)\s*(?:\n\s*\*\s*@|\*\/)/s
      .exec(docText(declaration))?.[1]
      ?.replace(/\s*\n\s*\*\s*/g, ' ')
      .trim();
    if (routing) groups[groupOf(declaration)] ??= routing;
  }
  for (const [group, routing] of Object.entries(GROUP_ROUTING))
    groups[group] ??= routing;
  return groups;
}

const macroFile = program.getSourceFile(`${sdkRoot}src/macro.ts`);
const macro = macroFile?.statements.find(
  (statement): statement is ts.ClassDeclaration =>
    ts.isClassDeclaration(statement) && statement.name?.text === 'Macro'
);
if (!macro) throw new Error('Macro class not found');

/** The SDK's entry class: `macro` in a program is an instance of it. */
export const macroClass: ts.ClassDeclaration = macro;
