import ts from "typescript";
import { checkReference } from "./reference.ts";
import { explainTreeDifference } from "./explain-tree.ts";
import { denoEmit } from "./deno-tree.ts";
import { parseTypescript, printTree, unwrapTreeParentheses } from "./tree.ts";
import { type CheckResult, type Program, programs, rustBatch } from "./io.ts";

export function judge(program: Program): CheckResult {
  const parsed = parseTypescript(program.src);
  const reference = checkReference(program.src);
  const accepted = parsed.diagnostics.length === 0 && reference.accepted;
  return {
    id: program.id,
    accepted,
    codes: reference.codes,
    tree: accepted ? printTree(parsed.file) : null,
    analysis: null,
  };
}
export async function differential(
  inputs: AsyncIterable<Program>,
  options: { referenceOnly?: boolean; command?: string[]; out: string },
) {
  const counts = {
    programs: 0,
    agreements: 0,
    soundness: 0,
    exactness: 0,
    tree: 0,
    caseAcceptance: 0,
    caseCodeChecked: 0,
    caseCodeAgreements: 0,
    caseCodeDisagreements: 0,
    referenceCaseDisagreements: 0,
    denoChecked: 0,
    denoAgreements: 0,
    denoMismatches: 0,
    denoErrors: 0,
    denoExplained: 0,
    explained: {} as Record<string, number>,
    judgeAccepted: 0,
    judgeRejected: 0,
  };
  async function* references() {
    for await (const program of inputs) {
      yield { program, result: judge(program) };
    }
  }
  const results = options.referenceOnly
    ? references()
    : rustBatch(inputs, undefined, options.command);
  for await (const { program, result } of results) {
    counts.programs++;
    const expected = options.referenceOnly ? result : judge(program);
    const categories: string[] = [];
    if (expected.accepted) counts.judgeAccepted++;
    else counts.judgeRejected++;
    let emittedTree: string | undefined;
    let emitError: string | undefined;
    if (expected.accepted && result.accepted) {
      counts.denoChecked++;
      try {
        const emitted = await denoEmit(program.src);
        emittedTree = printTree(
          parseTypescript(emitted, ts.ScriptKind.JS).file,
          {
            unwrapParentheses: true,
          },
        );
        if (result.tree && emittedTree === unwrapTreeParentheses(result.tree)) {
          counts.denoAgreements++;
        } else {
          // An explanation never excuses a Rust-vs-TypeScript tree mismatch.
          const explained = result.tree === expected.tree
            ? explainTreeDifference(program.src, emitted)
            : undefined;
          if (explained?.length) {
            counts.denoExplained++;
            for (const category of explained) {
              counts.explained[category] = (counts.explained[category] ?? 0) +
                1;
              categories.push(category);
            }
          } else {
            counts.denoMismatches++;
            categories.push("deno-tree");
          }
        }
      } catch (error) {
        counts.denoErrors++;
        emitError = String(error);
        categories.push("deno-error");
      }
    }
    if (result.accepted && !expected.accepted) {
      counts.soundness++;
      categories.push("soundness");
    } else if (!result.accepted && expected.accepted) {
      counts.exactness++;
      categories.push("exactness");
    } else if (result.accepted && result.tree !== expected.tree) {
      counts.tree++;
      categories.push("tree");
    } else counts.agreements++;
    if (program.expected) {
      if (
        expected.accepted !== program.expected.accepted ||
        program.expected.code && !expected.codes.includes(program.expected.code)
      ) {
        counts.referenceCaseDisagreements++;
        categories.push("reference-case");
      }
      if (result.accepted !== program.expected.accepted) {
        counts.caseAcceptance++;
        categories.push("case-acceptance");
      }
      if (program.expected.code) {
        counts.caseCodeChecked++;
        if (result.codes.includes(program.expected.code)) {
          counts.caseCodeAgreements++;
        } else {
          counts.caseCodeDisagreements++;
          categories.push("case-code");
        }
      }
    }
    if (categories.length) {
      await Deno.mkdir(options.out, { recursive: true });
      await Deno.writeTextFile(
        `${options.out}/${String(counts.programs).padStart(7, "0")}.json`,
        JSON.stringify(
          {
            categories,
            program,
            emittedTree,
            emitError,
            rust: options.referenceOnly ? null : result,
            judges: expected,
            reference: checkReference(program.src),
          },
          null,
          2,
        ) + "\n",
      );
    }
  }
  return counts;
}
if (import.meta.main) {
  const paths: string[] = [];
  let out = "crates/ai/code_mode/agent_language/harness/.triage/differential";
  let referenceOnly = false;
  let wrap = false;
  let command: string[] | undefined;
  for (let i = 0; i < Deno.args.length; i++) {
    const arg = Deno.args[i];
    if (arg === "--wrap") wrap = true;
    else if (arg === "--reference-only") referenceOnly = true;
    else if (arg === "--command") command = JSON.parse(Deno.args[++i]);
    else if (arg === "--out") out = Deno.args[++i];
    else if (arg.startsWith("--")) throw new Error(`Unknown option: ${arg}`);
    else paths.push(arg);
  }
  if (!paths.length) {
    paths.push(
      "crates/ai/code_mode/agent_language/harness/corpus",
      "crates/ai/code_mode/agent_language/harness/cases",
    );
  }
  const started = performance.now();
  const inputs = async function* () {
    for await (const input of programs(paths)) {
      yield input;
      if (wrap && !input.expected) {
        yield {
          id: `${input.id}:wrapped`,
          src:
            `export async function main({ macro, session, execution, module }: CodeContext) {\n${input.src}\n}`,
        };
      }
    }
  };
  const counts = await differential(inputs(), { referenceOnly, command, out });
  console.log(
    JSON.stringify({
      mode: referenceOnly
        ? "reference-only (no Rust comparison)"
        : "differential",
      ...counts,
      seconds: (performance.now() - started) / 1000,
    }),
  );
  if (
    counts.soundness + counts.exactness + counts.tree + counts.caseAcceptance +
    counts.caseCodeDisagreements + counts.referenceCaseDisagreements +
    counts.denoMismatches + counts.denoErrors
  ) Deno.exit(1);
}
