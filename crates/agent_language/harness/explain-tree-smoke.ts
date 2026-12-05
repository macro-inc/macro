import { explainTreeDifference } from "./explain-tree.ts";

/** Independent negative controls keep the explanation classifier conservative. */
export function runExplainedTreeSmoke(): { checked: number; passed: number } {
  const cases: {
    name: string;
    original: string;
    emitted: string;
    expected: string[] | undefined;
  }[] = [
    {
      name: "a regrouped logical chain is explained",
      original: "function f(a,b,c){return a || (b || c);}",
      emitted: "function f(a,b,c){return a || b || c;}",
      expected: ["swc-logical-regroup"],
    },
    {
      name: "a logical chain cannot change its operator mix",
      original: "function f(a,b,c){return a || (b && c);}",
      emitted: "function f(a,b,c){return (a || b) && c;}",
      expected: undefined,
    },
    {
      name: "a braced lone statement is explained",
      original: "function f(a,b){if (a) if (b) return 1;}",
      emitted: "function f(a,b){if (a) { if (b) return 1; }}",
      expected: ["swc-block-wrap"],
    },
    {
      name: "braces cannot move an else to another if",
      original: "function f(a,b){if (a) if (b) return 1; else return 2;}",
      emitted: "function f(a,b){if (a) { if (b) return 1; } else return 2;}",
      expected: undefined,
    },
    {
      name: "a negated literal product is explained",
      original: "function f(x){return -(2 * x);}",
      emitted: "function f(x){return -2 * x;}",
      expected: ["swc-negated-literal"],
    },
    {
      name: "negation of a sum is not distributed",
      original: "function f(x){return -(2 + x);}",
      emitted: "function f(x){return -2 + x;}",
      expected: undefined,
    },
    {
      name: "leading elision changes the bound index",
      original: "function f([,x]){}",
      emitted: "function f([x]){}",
      expected: undefined,
    },
    {
      name: "codegen may remove trailing holes but cannot add them",
      original: "function f([x,]){}",
      emitted: "function f([x,,]){}",
      expected: undefined,
    },
    {
      name: "holes cannot migrate between patterns",
      original: "function f([x,,],[y]){}",
      emitted: "function f([x],[y,,]){}",
      expected: undefined,
    },
    {
      name: "rename and elision do not excuse a changed result",
      original: "function f([x,,]){return x;}",
      emitted: "function f([y]){return 1;}",
      expected: undefined,
    },
    {
      name: "a reference must retain its binding identity",
      original: "function f(a){let b=2;return a;}",
      emitted: "function f(x){let y=2;return y;}",
      expected: undefined,
    },
    {
      name: "fixed member names remain observable",
      original: "function f(a){return a.x;}",
      emitted: "function f(b){return b.y;}",
      expected: undefined,
    },
    {
      name: "an unresolved name cannot become a local reference",
      original: "function f(a){return missing;}",
      emitted: "function f(b){return b;}",
      expected: undefined,
    },
    {
      name: "built-in calls retain the called member",
      original: "function f(a){return Math.abs(a);}",
      emitted: "function f(b){return Math.ceil(b);}",
      expected: undefined,
    },
    {
      name: "shorthand binding keys are not local names alone",
      original: "function f({a}){return a;}",
      emitted: "function f({b}){return b;}",
      expected: undefined,
    },
    {
      name: "object shorthand preserves its property key",
      original: "function f(a){return {a};}",
      emitted: "function f(b){return {b};}",
      expected: undefined,
    },
    {
      name: "exported declarations retain their public name",
      original: "export function f(a){return a;}",
      emitted: "export function g(a){return a;}",
      expected: undefined,
    },
    {
      name: "alpha equivalence does not erase literal values",
      original: "function f(a){return 1;}",
      emitted: "function f(b){return 2;}",
      expected: undefined,
    },
    {
      name: "a resolved local and all references may be renamed",
      original: "function f(a){return a;}",
      emitted: "function f(a1){return a1;}",
      expected: ["swc-hygienic-rename"],
    },
    {
      name: "elision-only binding normalizes to an empty binding",
      original: "function f([,]){}",
      emitted: "function f([]){}",
      expected: ["swc-trailing-binding-elision"],
    },
    {
      name: "both documented rewrites may occur together",
      original: "function f([a,,]){return a;}",
      emitted: "function f([a1]){return a1;}",
      expected: ["swc-hygienic-rename", "swc-trailing-binding-elision"],
    },
    {
      name: "identical trees need no explanation",
      original: "function f(a){return a;}",
      emitted: "function f(a){return a;}",
      expected: [],
    },
  ];
  let passed = 0;
  for (const entry of cases) {
    const actual = explainTreeDifference(entry.original, entry.emitted);
    if (JSON.stringify(actual) !== JSON.stringify(entry.expected)) {
      throw new Error(
        `${entry.name}: expected ${JSON.stringify(entry.expected)}, got ${
          JSON.stringify(actual)
        }`,
      );
    }
    passed++;
  }
  return { checked: cases.length, passed };
}

if (import.meta.main) console.log(JSON.stringify(runExplainedTreeSmoke()));
