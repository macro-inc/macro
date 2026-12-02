# Repository checks

Repository rules that a short script can check: file layout, naming, the shape
of the tree. Code structure belongs in [`rules/ast-grep/`](../rules/ast-grep/).

Run them all with `just checks` (or `python3 checks/run.py`); `just check` and
CI's Conventions workflow run them too.

## Add a rule

1. Add `checks/<rule_name>.py`, standard library only, runnable as
   `python3 checks/<rule_name>.py` from the repository root.
2. Start it with a docstring: the rule and why it exists.
3. Print each finding as `path: message` and exit non-zero when there is one.
4. Fix the existing offenders in the same change rather than allowlisting them.

5. Add a test to `checks/tests/` that builds a throwaway tree with the mistake
   and shows the rule fails on it.

`run.py` finds the new file by itself; there is nothing to register.
