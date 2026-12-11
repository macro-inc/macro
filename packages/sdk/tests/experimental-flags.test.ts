import { describe, expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import {
  readDeclaredFlagKeys,
  validateExperimentalSource,
  validateSdkExperimentalFlags,
} from '../scripts/experimental-flags';

const repoRoot = join(import.meta.dir, '../../..');
const featureFlagsPath = join(repoRoot, 'feature-flags.json');
const sdkSrcDir = join(import.meta.dir, '../src');
const sdkReadmePath = join(import.meta.dir, '../README.md');

const fixtureFlags = new Set(['enable-alpha', 'enable-beta']);

describe('@experimental <feature-flag-name> validation', () => {
  test('accepts a valid single @experimental flag tag', () => {
    const result = validateExperimentalSource(
      'entities/example/namespace.ts',
      `export class ExampleNamespace {
        /**
         * Run alpha work.
         * @experimental enable-alpha
         * @readonly
         */
        async run(): Promise<void> {}
      }`,
      fixtureFlags,
    );
    expect(result.errors).toEqual([]);
    expect(result.tags).toEqual([
      {
        file: 'entities/example/namespace.ts',
        line: 4,
        flag: 'enable-alpha',
        symbol: 'ExampleNamespace.run',
      },
    ]);
  });

  test('accepts multiple distinct @experimental tags on one declaration and across declarations', () => {
    const result = validateExperimentalSource(
      'entities/example/namespace.ts',
      `/**
       * Experimental namespace.
       * @experimental enable-alpha
       */
      export class ExampleNamespace {
        /**
         * Requires two flags.
         * @experimental enable-alpha
         * @experimental enable-beta
         */
        async both(): Promise<void> {}
      }`,
      fixtureFlags,
    );
    expect(result.errors).toEqual([]);
    expect(result.tags.map((t) => [t.symbol, t.flag])).toEqual([
      ['ExampleNamespace', 'enable-alpha'],
      ['ExampleNamespace.both', 'enable-alpha'],
      ['ExampleNamespace.both', 'enable-beta'],
    ]);
  });

  test('rejects a bare @experimental tag with no flag name', () => {
    const result = validateExperimentalSource(
      'entities/example/namespace.ts',
      `export class ExampleNamespace {
        /**
         * Missing flag name.
         * @experimental
         */
        async run(): Promise<void> {}
      }`,
      fixtureFlags,
    );
    expect(result.tags).toEqual([]);
    expect(result.errors).toHaveLength(1);
    expect(result.errors[0]?.message).toContain('requires a feature flag name');
  });

  test('rejects malformed flag keys, trailing prose, and multi-line tag prose', () => {
    const result = validateExperimentalSource(
      'entities/example/namespace.ts',
      `export class ExampleNamespace {
        /**
         * @experimental enable-alpha extra words
         */
        a() {}
        /**
         * @experimental ENABLE_ALPHA
         */
        b() {}
        /**
         * @experimental enable--alpha
         */
        c() {}
        /**
         * @experimental enable-alpha
         * Extra prose on the next line.
         */
        d() {}
      }`,
      fixtureFlags,
    );
    expect(result.tags).toEqual([]);
    expect(result.errors).toHaveLength(4);
    for (const error of result.errors) {
      expect(error.message).toContain('single kebab-case feature flag key');
    }
  });

  test('rejects undeclared or removed flag keys', () => {
    const result = validateExperimentalSource(
      'entities/example/namespace.ts',
      `export class ExampleNamespace {
        /**
         * @experimental enable-removed-flag
         */
        run() {}
      }`,
      fixtureFlags,
    );
    expect(result.tags).toEqual([]);
    expect(result.errors).toHaveLength(1);
    expect(result.errors[0]?.message).toContain('enable-removed-flag');
    expect(result.errors[0]?.message).toContain(
      'not declared in feature-flags.json',
    );
  });

  test('rejects duplicate @experimental tags for the same flag in one JSDoc block', () => {
    const result = validateExperimentalSource(
      'entities/example/namespace.ts',
      `export class ExampleNamespace {
        /**
         * @experimental enable-alpha
         * @experimental enable-alpha
         */
        run() {}
      }`,
      fixtureFlags,
    );
    expect(result.errors).toHaveLength(1);
    expect(result.errors[0]?.message).toContain('duplicate @experimental flag');
  });

  test('ignores @experimental in inline prose, line comments, plain block comments, and string/template literals', () => {
    const result = validateExperimentalSource(
      'entities/example/namespace.ts',
      `// @experimental not-a-jsdoc
      /* @experimental also-not-jsdoc */
      /**
       * Inline mention of \`@experimental enable-nope\` is prose, not a tag.
       */
      export const s = "/** @experimental not-in-string */";
      export const t = \`/** @experimental not-in-template */\`;`,
      fixtureFlags,
    );
    expect(result.errors).toEqual([]);
    expect(result.tags).toEqual([]);
  });

  test('every @experimental tag in packages/sdk/src references a declared flag in feature-flags.json', () => {
    const declared = readDeclaredFlagKeys(featureFlagsPath);
    const result = validateSdkExperimentalFlags(sdkSrcDir, declared);
    expect(result.errors).toEqual([]);
    expect(result.tags.length).toBeGreaterThan(0);
  });

  test('packages/sdk/README.md includes the Experimental APIs section documenting @experimental', () => {
    const readme = readFileSync(sdkReadmePath, 'utf8');
    expect(readme).toContain('### Experimental APIs');
    expect(readme).toContain('@experimental <feature-flag-name>');
  });
});
