import ts from "typescript";
import { transpile } from "@deno/emit";
import { parseTypescript, printTree } from "./tree.ts";

// emit 0.46.0 embeds deno_ast 0.42.0 (its release Cargo.lock). This is an
// independent SWC parser/transpiler, not the newer parser shipped in Deno 2.9.6.
// https://github.com/denoland/deno_emit/blob/0.46.0/Cargo.lock
export async function denoEmit(src: string): Promise<string> {
  const specifier = "file:///agent-language-oracle/main.ts";
  const output = await transpile(specifier, {
    compilerOptions: {
      sourceMap: false,
      inlineSourceMap: false,
      inlineSources: false,
    },
    load(url) {
      if (url !== specifier) {
        throw new Error(`Unexpected module in transpiler judge: ${url}`);
      }
      return Promise.resolve({ kind: "module", specifier, content: src });
    },
  });
  const javascript = output.get(specifier);
  if (javascript === undefined) {
    throw new Error("Deno transpiler produced no JavaScript");
  }
  return javascript;
}

export async function denoTree(src: string): Promise<string> {
  const javascript = await denoEmit(src);
  const { file, diagnostics } = parseTypescript(javascript, ts.ScriptKind.JS);
  if (diagnostics.length) {
    throw new Error("Deno transpiler emitted invalid JavaScript");
  }
  return printTree(file, { unwrapParentheses: true });
}
