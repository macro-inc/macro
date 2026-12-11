// Scanner and validator for `@experimental <feature-flag-name>` JSDoc tags
// across `packages/sdk/src/`. Shared by flagPig (dashboard + CLI) and SDK
// validation tests. Dependency-free: runs in plain Bun without node_modules.

import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join, relative } from 'node:path';

/** Matches `feature-flags.json`'s kebab-case key rule (`feature_flags_core/build.rs`). */
export const FLAG_KEY_RE = /^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$/;

const TAG_LINE_RE = /^\s*(?:\*\s*)?@experimental(?=$|\s)(.*)$/;
const ANY_TAG_LINE_RE = /^\s*(?:\*\s*)?@[a-zA-Z]/;
const JSDOC_LINE_PREFIX_RE = /^\s*(?:\*\s?)?/;

export type SdkExperimentalRef = { flag: string; symbol: string };

export interface ExperimentalTagRef {
  file: string;
  line: number;
  flag: string;
  symbol?: string;
}

export interface ExperimentalValidationError {
  file: string;
  line: number;
  message: string;
}

export interface ExperimentalScanResult {
  tags: ExperimentalTagRef[];
  errors: ExperimentalValidationError[];
}

interface JsDocBlock {
  startLine: number;
  body: string;
  endOffset: number;
}

interface ScannerState {
  source: string;
  index: number;
  line: number;
  templateBraces: number[];
}

export function isSdkSourceFile(name: string): boolean {
  return (
    name.endsWith('.ts') &&
    !name.endsWith('.test.ts') &&
    !name.endsWith('.spec.ts')
  );
}

function collectTsFiles(dir: string, out: string[] = []): string[] {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    if (entry.name === '__tests__' || entry.name === 'node_modules') continue;
    const full = join(dir, entry.name);
    if (entry.isDirectory()) collectTsFiles(full, out);
    else if (entry.isFile() && isSdkSourceFile(entry.name)) out.push(full);
  }
  return out;
}

function skipLineComment(state: ScannerState): void {
  state.index += 2;
  while (
    state.index < state.source.length &&
    state.source[state.index] !== '\n'
  ) {
    state.index += 1;
  }
}

function scanBlockComment(state: ScannerState): JsDocBlock | undefined {
  const { source } = state;
  const n = source.length;
  const i = state.index;
  const isJsDoc =
    i + 2 < n && source[i + 2] === '*' && !(i + 3 < n && source[i + 3] === '/');
  const startLine = state.line;
  const bodyStart = isJsDoc ? i + 3 : i + 2;
  state.index = i + 2;
  while (
    state.index + 1 < n &&
    !(source[state.index] === '*' && source[state.index + 1] === '/')
  ) {
    if (source[state.index] === '\n') state.line += 1;
    state.index += 1;
  }
  const bodyEnd = state.index;
  state.index = state.index + 1 < n ? state.index + 2 : n;
  return isJsDoc
    ? {
        startLine,
        body: source.slice(bodyStart, bodyEnd),
        endOffset: state.index,
      }
    : undefined;
}

function skipQuotedString(state: ScannerState, quote: string): void {
  const { source } = state;
  const n = source.length;
  state.index += 1;
  while (state.index < n) {
    const c = source[state.index];
    if (c === '\\') {
      if (state.index + 1 < n && source[state.index + 1] === '\n')
        state.line += 1;
      state.index += 2;
      continue;
    }
    if (c === '\n') {
      state.line += 1;
      state.index += 1;
      return;
    }
    state.index += 1;
    if (c === quote) return;
  }
}

function scanTemplateBody(state: ScannerState): void {
  const { source } = state;
  const n = source.length;
  while (state.index < n) {
    const c = source[state.index];
    if (c === '\\') {
      if (state.index + 1 < n && source[state.index + 1] === '\n')
        state.line += 1;
      state.index += 2;
      continue;
    }
    if (c === '\n') {
      state.line += 1;
      state.index += 1;
      continue;
    }
    if (c === '`') {
      state.index += 1;
      return;
    }
    if (c === '$' && state.index + 1 < n && source[state.index + 1] === '{') {
      state.templateBraces.push(0);
      state.index += 2;
      return;
    }
    state.index += 1;
  }
}

function stepTemplateBrace(state: ScannerState, ch: string): boolean {
  if (state.templateBraces.length === 0) return false;
  if (ch === '{') {
    state.templateBraces[state.templateBraces.length - 1] += 1;
    state.index += 1;
    return true;
  }
  if (ch === '}') {
    if (state.templateBraces[state.templateBraces.length - 1] === 0) {
      state.templateBraces.pop();
      state.index += 1;
      scanTemplateBody(state);
      return true;
    }
    state.templateBraces[state.templateBraces.length - 1] -= 1;
    state.index += 1;
    return true;
  }
  return false;
}

/**
 * Extract every `/** ... *\/` JSDoc block with its 1-based start line, skipping
 * strings, template literal text, line comments, and plain block comments.
 */
export function extractJsDocBlocks(source: string): JsDocBlock[] {
  const blocks: JsDocBlock[] = [];
  const state: ScannerState = { source, index: 0, line: 1, templateBraces: [] };

  while (state.index < source.length) {
    const ch = source[state.index];
    const next = source[state.index + 1];
    if (ch === '\n') {
      state.line += 1;
      state.index += 1;
    } else if (ch === '/' && next === '/') {
      skipLineComment(state);
    } else if (ch === '/' && next === '*') {
      const block = scanBlockComment(state);
      if (block) blocks.push(block);
    } else if (ch === "'" || ch === '"') {
      skipQuotedString(state, ch);
    } else if (ch === '`') {
      state.index += 1;
      scanTemplateBody(state);
    } else if (!stepTemplateBrace(state, ch ?? '')) {
      state.index += 1;
    }
  }

  return blocks;
}

/**
 * Extract `(lineOffset, rawContent)` for each `@experimental` block tag in a
 * JSDoc body, matching TypeDoc's block-tag boundary (stopping at the next
 * `@tag` line or end of comment).
 */
function extractExperimentalBlocks(
  body: string,
): Array<{ offset: number; content: string }> {
  const lines = body.split(/\r?\n/);
  const found: Array<{ offset: number; content: string }> = [];
  let idx = 0;
  while (idx < lines.length) {
    const match = TAG_LINE_RE.exec(lines[idx] ?? '');
    if (!match) {
      idx += 1;
      continue;
    }
    const offset = idx;
    const parts = [(match[1] ?? '').trim()];
    idx += 1;
    while (idx < lines.length && !ANY_TAG_LINE_RE.test(lines[idx] ?? '')) {
      const text = (lines[idx] ?? '').replace(JSDOC_LINE_PREFIX_RE, '').trim();
      if (text) parts.push(text);
      idx += 1;
    }
    found.push({ offset, content: parts.filter(Boolean).join('\n') });
  }
  return found;
}

/** Strip comments and string/template bodies before `limit` for brace-depth scope tracking. */
function stripToCode(source: string, limit: number): string {
  const state: ScannerState = {
    source: source.slice(0, limit),
    index: 0,
    line: 1,
    templateBraces: [],
  };
  let out = '';
  while (state.index < state.source.length) {
    const ch = state.source[state.index];
    const next = state.source[state.index + 1];
    if (ch === '/' && next === '/') {
      skipLineComment(state);
    } else if (ch === '/' && next === '*') {
      scanBlockComment(state);
    } else if (ch === "'" || ch === '"') {
      skipQuotedString(state, ch);
    } else if (ch === '`') {
      state.index += 1;
      scanTemplateBody(state);
    } else if (!stepTemplateBrace(state, ch ?? '')) {
      out += ch;
      state.index += 1;
    }
  }
  return out;
}

/** Find the active enclosing `class` or `interface` name at `endOffset`, if any. */
function findEnclosingContainer(
  source: string,
  endOffset: number,
): string | undefined {
  const code = stripToCode(source, endOffset);
  let depth = 0;
  let pending: string | undefined;
  const containers: Array<{ name: string; depth: number }> = [];
  const declRe = /\b(?:class|interface)\s+([A-Za-z_]\w*)/y;

  for (let i = 0; i < code.length; i += 1) {
    const ch = code[i];
    if (ch === '{') {
      depth += 1;
      if (pending) {
        containers.push({ name: pending, depth });
        pending = undefined;
      }
      continue;
    }
    if (ch === '}') {
      if (
        containers.length > 0 &&
        containers[containers.length - 1]?.depth === depth
      ) {
        containers.pop();
      }
      depth = Math.max(0, depth - 1);
      continue;
    }
    if (ch === ';' && pending) {
      pending = undefined;
      continue;
    }
    if (ch === 'c' || ch === 'i') {
      declRe.lastIndex = i;
      const match = declRe.exec(code);
      if (match) {
        pending = match[1];
        i = declRe.lastIndex - 1;
      }
    }
  }

  return containers[containers.length - 1]?.name;
}

/** Infer a human-readable symbol name for a declaration following a JSDoc block. */
function inferSymbol(source: string, endOffset: number): string | undefined {
  const after = source.slice(endOffset).replace(/^\s+/, '');
  const firstLine = after.split('\n', 1)[0] ?? '';

  const classMatch =
    /^(?:export\s+)?(?:abstract\s+)?class\s+([A-Za-z_]\w*)/.exec(firstLine);
  if (classMatch) return classMatch[1];

  const topLevelMatch =
    /^(?:export\s+)?(?:(?:async\s+)?function|interface|type|const|enum)\s+([A-Za-z_]\w*)/.exec(
      firstLine,
    );
  if (topLevelMatch) return topLevelMatch[1];

  const memberMatch =
    /^(?:public\s+|protected\s+|private\s+|static\s+|readonly\s+|override\s+|async\s+|get\s+|set\s+)*([A-Za-z_]\w*)\??\s*(?:<|\(|=|:)/.exec(
      firstLine,
    );
  if (!memberMatch) return undefined;
  const member = memberMatch[1];
  const container = findEnclosingContainer(source, endOffset);
  return container ? `${container}.${member}` : member;
}

/** Validate every `@experimental` tag in one TypeScript source string. */
export function validateExperimentalSource(
  file: string,
  source: string,
  declaredFlags: ReadonlySet<string>,
): ExperimentalScanResult {
  const tags: ExperimentalTagRef[] = [];
  const errors: ExperimentalValidationError[] = [];

  for (const block of extractJsDocBlocks(source)) {
    const seenInBlock = new Set<string>();
    const symbol = inferSymbol(source, block.endOffset);
    for (const { offset, content } of extractExperimentalBlocks(block.body)) {
      const line = block.startLine + offset;
      if (!content) {
        errors.push({
          file,
          line,
          message:
            '@experimental tag requires a feature flag name from feature-flags.json',
        });
        continue;
      }
      if (!FLAG_KEY_RE.test(content)) {
        errors.push({
          file,
          line,
          message: `@experimental tag must name a single kebab-case feature flag key, got ${JSON.stringify(content)}`,
        });
        continue;
      }
      if (!declaredFlags.has(content)) {
        errors.push({
          file,
          line,
          message: `@experimental flag ${JSON.stringify(content)} is not declared in feature-flags.json`,
        });
        continue;
      }
      if (seenInBlock.has(content)) {
        errors.push({
          file,
          line,
          message: `duplicate @experimental flag ${JSON.stringify(content)} in the same JSDoc comment`,
        });
        continue;
      }
      seenInBlock.add(content);
      tags.push({ file, line, flag: content, ...(symbol ? { symbol } : {}) });
    }
  }

  return { tags, errors };
}

/** Validate all non-test TypeScript files under `sdkSrcDir` against `declaredFlags`. */
export function validateSdkExperimentalFlags(
  sdkSrcDir: string,
  declaredFlags: ReadonlySet<string>,
): ExperimentalScanResult {
  const tags: ExperimentalTagRef[] = [];
  const errors: ExperimentalValidationError[] = [];

  for (const fullPath of collectTsFiles(sdkSrcDir).sort()) {
    const rel = relative(sdkSrcDir, fullPath).replaceAll('\\', '/');
    const source = readFileSync(fullPath, 'utf8');
    const result = validateExperimentalSource(rel, source, declaredFlags);
    tags.push(...result.tags);
    errors.push(...result.errors);
  }

  return { tags, errors };
}

/** Read declared flag keys from `feature-flags.json`. */
export function readDeclaredFlagKeys(featureFlagsPath: string): Set<string> {
  const parsed = JSON.parse(readFileSync(featureFlagsPath, 'utf8')) as unknown;
  if (typeof parsed !== 'object' || parsed === null || Array.isArray(parsed)) {
    throw new Error(`${featureFlagsPath}: expected a JSON object`);
  }
  return new Set(Object.keys(parsed));
}

/** Extract valid `@experimental <flag-key>` references from one source string. */
export function parseSdkExperimentalFromSource(
  source: string,
  fallbackName: string,
): SdkExperimentalRef[] {
  const refs: SdkExperimentalRef[] = [];
  for (const block of extractJsDocBlocks(source)) {
    const symbol = inferSymbol(source, block.endOffset) ?? fallbackName;
    for (const { content } of extractExperimentalBlocks(block.body)) {
      if (FLAG_KEY_RE.test(content)) refs.push({ flag: content, symbol });
    }
  }
  return refs;
}

/**
 * Scan `sdkSrcDir` for `@experimental <flag-key>` JSDoc annotations and return
 * a map of flag key to sorted unique SDK symbol names. Returns `{}` when
 * `sdkSrcDir` does not exist.
 */
export function readSdkExperimental(
  sdkSrcDir: string,
): Record<string, string[]> {
  if (!existsSync(sdkSrcDir)) return {};
  const byFlag = new Map<string, Set<string>>();
  for (const file of collectTsFiles(sdkSrcDir).sort()) {
    const fallback = relative(sdkSrcDir, file).replaceAll('\\', '/');
    const source = readFileSync(file, 'utf8');
    for (const { flag, symbol } of parseSdkExperimentalFromSource(
      source,
      fallback,
    )) {
      let symbols = byFlag.get(flag);
      if (!symbols) {
        symbols = new Set();
        byFlag.set(flag, symbols);
      }
      symbols.add(symbol);
    }
  }
  return Object.fromEntries(
    [...byFlag.entries()]
      .sort(([a], [b]) => a.localeCompare(b))
      .map(([flag, symbols]) => [flag, [...symbols].sort()]),
  );
}
