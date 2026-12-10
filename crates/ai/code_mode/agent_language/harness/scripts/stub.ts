/** Protocol fixture only: this is NOT an independent judge or Rust validation. */
import { lines } from "../io.ts";
import { judge } from "../differential.ts";
for await (const line of lines(Deno.stdin.readable)) {
  if (!line.trim()) continue;
  const result = judge(JSON.parse(line));
  if (Deno.args.includes("--mutate")) {
    result.accepted = !result.accepted;
    result.tree = null;
  }
  console.log(JSON.stringify(result));
}
