| scenario | tool | cache | n | median wall | min–max wall | median CPU (user+sys) | max RSS | exit | load 1m (before) | kache hits | commit |
|---|---|---|---|---|---|---|---|---|---|---|---|
| env.bun_install.noop | current | warm | 6 | 7.7 s | 0.5 s–4.0 min | 2.0 s | 0.1 GiB | 0 | 29–179 | – | ecbbe189ed3 |
| build.stack.cold.nocache | current | cold-nocache | 1 | 11.3 min | 11.3 min–11.3 min | 55.6 min | 8.4 GiB | 0 | 157–157 | – | ecbbe189ed3 |
| build.stack.cold.cached | current | cold-kache | 3 | 5.4 min | 3.0 min–8.8 min | 5.1 min | 9.0 GiB | 0 | 101–213 | 100% | ecbbe189ed3 |
| build.stack.noop | current | warm | 3 | 99.7 s | 90.8 s–2.5 min | 55.3 s | 3.4 GiB | 0 | 124–131 | 100% | ecbbe189ed3 |
| build.stack.incr.leaf | current | incremental | 3 | 64.9 s | 58.5 s–84.0 s | 55.9 s | 3.4 GiB | 0 | 77–167 | 100% | ecbbe189ed3 |
| build.stack.incr.core | current | incremental | 3 | 4.9 min | 3.6 min–7.4 min | 10.0 min | 9.5 GiB | 0 | 57–95 | 100% | ecbbe189ed3 |
| run_local.fresh_instance | current | warm | 3 | 2.3 min | 2.2 min–2.4 min | 1.7 s | 0.2 GiB | 0 | 56–130 | – | ecbbe189ed3 |
| run_local.restart | current | warm | 3 | 4.2 min | 3.2 min–5.6 min | 2.9 s | 0.2 GiB | 0 | 105–113 | – | ecbbe189ed3 |
| run_local.rebuild.leaf | current | incremental | 3 | 2.4 min | 2.2 min–2.6 min | 2.8 s | 0.2 GiB | 0 | 49–55 | – | ecbbe189ed3 |
| test.rust.crates | current | warm | 3 | 4.1 s | 3.8 s–12.9 s | 3.5 s | 0.3 GiB | 0 | 48–53 | – | ecbbe189ed3 |
| test.rust.incr.core | current | incremental | 3 | 3.6 s | 3.4 s–8.2 s | 3.5 s | 0.3 GiB | 0 | 55–58 | – | ecbbe189ed3 |
| test.web.vitest | current | warm | 3 | 4.5 min | 4.5 min–5.0 min | 84.2 min | 4.5 GiB | -6 (failed) | 124–140 | – | ecbbe189ed3 |
| test.web.incr | current | incremental | 3 | 19.4 s | 17.6 s–20.5 s | 22.6 s | 0.8 GiB | 0 | 89–106 | – | ecbbe189ed3 |
| check.web.tsc | current | incremental | 3 | 20.8 s | 20.7 s–22.3 s | 101.3 s | 9.0 GiB | 0 | 81–95 | – | ecbbe189ed3 |
| check.fast | current | incremental | 3 | 45.1 s | 43.5 s–45.3 s | 101.7 s | 3.1 GiB | 0 | 40–73 | – | ecbbe189ed3 |
| check.rust | current | warm | 3 | 86.5 s | 83.2 s–2.4 min | 29.3 s | 2.1 GiB | 0 | 65–88 | 100% | ecbbe189ed3 |
| check.rust.incr.core | current | incremental | 3 | 2.5 min | 2.1 min–4.2 min | 6.0 min | 2.4 GiB | 0 | 67–89 | 100% | ecbbe189ed3 |
| check.clippy | current | warm | 3 | 44.9 s | 40.5 s–88.2 s | 43.3 s | 2.4 GiB | 0 | 28–42 | 100% | ecbbe189ed3 |
| check.full | current | incremental | 3 | 2.3 min | 103.7 s–2.6 min | 3.9 min | 8.8 GiB | 0 | 32–57 | 100% | ecbbe189ed3 |
| fresh.worktree_add | current | fresh-worktree | 3 | 17.4 s | 14.4 s–23.0 s | 10.5 s | 0.7 GiB | 0 | 57–65 | – | ecbbe189ed3 |
| fresh.devshell | current | fresh-worktree | 3 | 10.1 s | 9.3 s–65.2 s | 3.1 s | 0.2 GiB | 0 | 48–70 | – | ecbbe189ed3 |
| fresh.bun_install | current | fresh-worktree | 3 | 22.5 s | 21.5 s–115.2 s | 11.3 s | 0.1 GiB | 0 | 60–107 | – | ecbbe189ed3 |
| fresh.stack_build | current | fresh-worktree | 2 | 6.8 min | 5.2 min–8.5 min | 13.9 min | 9.2 GiB | 0 | 48–160 | 98% | ecbbe189ed3 |
| fresh.run_local | current | fresh-worktree | 1 | 7.1 min | 7.1 min–7.1 min | 3.1 min | 0.7 GiB | 0 | 48–48 | 99% | ecbbe189ed3 |
| build.workspace.cold.nocache | current | cold-nocache | 1 | 9.3 min | 9.3 min–9.3 min | 61.8 min | 8.4 GiB | 0 | 120–120 | – | ecbbe189ed3 |
| build.workspace.cold.cached | current | cold-kache | 2 | 3.9 min | 78.5 s–6.4 min | 4.3 min | 1.0 GiB | 0 | 40–55 | 100% | ecbbe189ed3 |
| build.workspace.noop | current | warm | 3 | 74.8 s | 68.5 s–76.0 s | 68.5 s | 3.4 GiB | 0 | 59–70 | 100% | ecbbe189ed3 |
| test.rust.workspace.build | current | warm | 1 | 19.5 min | 19.5 min–19.5 min | 93.6 min | 7.8 GiB | 0 | 30–30 | 1% | ecbbe189ed3 |
| footprint.current | current | warm | 1 | 0.0 s | 0.0 s–0.0 s | 0.0 s | 0.0 GiB | 0 | 10–10 | – | 1724622ef03 |
| env.devshell | current | warm | 3 | 7.6 s | 6.4 s–8.2 s | 2.6 s | 0.2 GiB | 0 | 23–25 | – | b64e564971c |
| env.devshell.dirty | current | incremental | 3 | 37.6 s | 34.4 s–46.2 s | 12.7 s | 0.5 GiB | 0 | 21–27 | – | b64e564971c |
| build.stack.noop.fixedinput | current | warm | 3 | 2.8 s | 2.5 s–7.7 s | 2.3 s | 0.3 GiB | 0 | 26–26 | – | b64e564971c |
| build.stack.incr.leaf.fixedinput | current | incremental | 3 | 35.7 s | 33.8 s–45.3 s | 21.4 s | 3.5 GiB | 0 | 32–46 | – | b64e564971c |
| build.stack.incr.core.fixedinput | current | incremental | 3 | 2.3 min | 2.2 min–6.6 min | 7.0 min | 9.5 GiB | 0 | 30–68 | – | b64e564971c |
| run_local.fresh_instance.fixedinput | current | warm | 3 | 33.3 s | 32.0 s–37.3 s | 2.2 s | 0.2 GiB | 0 | 26–34 | – | b64e564971c |
| check.rust.fixedinput | current | warm | 3 | 6.8 s | 6.2 s–11.7 s | 5.4 s | 0.4 GiB | 0 | 19–22 | 100% | b64e564971c |
| check.clippy.fixedinput | current | warm | 3 | 36.0 s | 24.8 s–53.1 s | 22.0 s | 2.0 GiB | 0 | 21–42 | 100% | b64e564971c |
| test.web.vitest.shards | current | warm | 3 | 6.3 min | 6.3 min–6.6 min | 83.4 min | 3.6 GiB | 1 (failed) | 21–25 | – | b64e564971c |
| build.stack.noop | bazel | warm | 3 | 0.8 s | 0.7 s–1.7 s | 10.8 s | 0.0 GiB | 0 | 22–23 | – | 0988b3c0d57 |
| test.rust.crates | bazel | warm | 3 | 0.8 s | 0.7 s–0.9 s | 12.8 s | 0.0 GiB | 0 | 22–22 | – | 0988b3c0d57 |
| test.rust.crates.rerun | bazel | warm | 3 | 1.2 s | 0.7 s–46.3 s | 13.0 s | 0.0 GiB | 0 | 16–21 | – | 0988b3c0d57 |
| build.stack.incr.leaf | bazel | incremental | 1 | 3.2 min | 3.2 min–3.2 min | 6.8 min | 0.0 GiB | 0 | 18–18 | – | 72116b65e51 |
| build.stack.incr.core | bazel | incremental | 1 | 7.4 min | 7.4 min–7.4 min | 31.9 min | 0.0 GiB | 0 | 17–17 | – | 72116b65e51 |
| test.rust.incr.core | bazel | incremental | 1 | 5.5 s | 5.5 s–5.5 s | 9.8 s | 0.0 GiB | 0 | 16–16 | – | 72116b65e51 |
| check.web.tsc | bazel | incremental | 1 | 20.0 s | 20.0 s–20.0 s | 118.5 s | 0.0 GiB | 0 | 16–16 | – | 8bf9f035882 |
| check.web.lint | bazel | incremental | 1 | 13.9 s | 13.9 s–13.9 s | 2.9 min | 0.0 GiB | 0 | 21–21 | – | 8bf9f035882 |
| check.web.lint | current | incremental | 1 | 20.3 s | 20.3 s–20.3 s | 2.4 min | 7.9 GiB | 0 | 30–30 | – | 8bf9f035882 |
| test.web.vitest.shards | bazel | warm | 1 | 0.9 s | 0.9 s–0.9 s | 13.2 s | 0.0 GiB | 3 (failed) | 17–17 | – | 8bf9f035882 |
| test.web.vitest.shards.incr | bazel | incremental | 1 | 4.6 min | 4.6 min–4.6 min | 85.1 min | 0.0 GiB | 3 (failed) | 17–17 | – | 8bf9f035882 |
| fresh.stack_build | bazel | fresh-worktree | 1 | 35.9 s | 35.9 s–35.9 s | 3.2 min | 0.0 GiB | 0 | 20–20 | – | 0fd37dd2616 |
| fresh.run_local | bazel | fresh-worktree | 1 | 3.0 min | 3.0 min–3.0 min | 7.5 min | 0.7 GiB | 0 | 18–18 | – | 0fd37dd2616 |
| footprint.bazel | bazel | warm | 1 | 0.0 s | 0.0 s–0.0 s | 0.0 s | 0.0 GiB | 0 | 23–23 | – | 1724622ef03 |
| check.clippy.incr.core | current | incremental | 1 | 2.5 min | 2.5 min–2.5 min | 9.9 min | 6.8 GiB | 0 | 10–10 | 100% | 08411e203ee |
| check.clippy | bazel | warm | 1 | 1.2 s | 1.2 s–1.2 s | 18.8 s | 0.0 GiB | 0 | 17–17 | – | 8cdbd82a819 |
| check.clippy.incr.core | bazel | incremental | 1 | 8.3 min | 8.3 min–8.3 min | 44.7 min | 0.0 GiB | 0 | 19–19 | – | 8cdbd82a819 |
| build.workspace.noop | bazel | warm | 1 | 1.9 s | 1.9 s–1.9 s | 18.6 s | 0.0 GiB | 0 | 23–23 | – | 8cdbd82a819 |
| test.rust.workspace | bazel | warm | 1 | 4.0 s | 4.0 s–4.0 s | 42.5 s | 0.0 GiB | 3 (failed) | 30–30 | – | 8cdbd82a819 |
| test.rust.workspace.rerun | bazel | warm | 1 | 3.0 min | 3.0 min–3.0 min | 18.1 min | 0.0 GiB | 3 (failed) | 28–28 | – | 8cdbd82a819 |
| build.stack.cold.cached | bazel | cold-disk-cache | 1 | 36.1 s | 36.1 s–36.1 s | 3.3 min | 0.0 GiB | 0 | 24–24 | – | 3dcce4adafe |
| build.stack.cold.nocache | bazel | cold-nocache | 1 | 8.8 min | 8.8 min–8.8 min | 61.1 min | 0.0 GiB | 0 | 27–27 | – | 3dcce4adafe |
| run_local.fresh_instance | bazel | warm | 3 | 24.1 s | 23.4 s–35.0 s | 31.7 s | 0.2 GiB | 0 | 19–24 | – | b160192f764 |
| run_local.restart | bazel | warm | 3 | 23.3 s | 21.2 s–29.9 s | 33.0 s | 0.2 GiB | 0 | 19–23 | – | b160192f764 |
| run_local.rebuild.leaf | bazel | incremental | 3 | 3.0 min | 3.0 min–3.4 min | 5.6 min | 0.2 GiB | 0 | 16–23 | – | b160192f764 |

Warm-up runs (first run of a scenario, recorded but not in the medians):

| scenario | tool | wall | CPU | exit | load 1m (before) | kache hits |
|---|---|---|---|---|---|---|
| env.bun_install.noop | current | 18.2 s | 1.6 s | 0 | 18 | – |
| build.stack.cold.cached | current | 17.5 min | 27.4 min | 0 | 215 | 94% |
| build.stack.noop | current | 7.4 min | 10.6 min | 0 | 232 | 100% |
| run_local.fresh_instance | current | 5.3 min | 2.8 s | 0 | 54 | – |
| test.rust.crates | current | 2.7 min | 34.3 s | 0 | 46 | 84% |
| test.web.vitest | current | 7.7 min | 100.8 min | -6 | 62 | 100% |
| check.rust | current | 7.2 min | 31.1 min | 0 | 35 | 71% |
| check.clippy | current | 8.3 min | 29.0 min | 0 | 119 | 86% |
| check.full | current | 2.1 min | 3.7 min | 0 | 36 | 100% |
| build.workspace.cold.cached | current | 15.5 min | 53.7 min | 0 | 71 | 35% |
| build.workspace.noop | current | 6.0 min | 8.9 min | 0 | 65 | 100% |
| env.devshell | current | 6.1 s | 2.7 s | 0 | 27 | – |
| build.stack.noop.fixedinput | current | 5.0 min | 18.6 min | 0 | 28 | 71% |
| run_local.fresh_instance.fixedinput | current | 98.1 s | 1.6 s | 0 | 35 | – |
| check.rust.fixedinput | current | 4.2 min | 21.7 min | 0 | 37 | 91% |
| check.clippy.fixedinput | current | 6.2 min | 17.8 min | 0 | 19 | 98% |
| test.web.vitest.shards | current | 6.5 min | 84.7 min | 1 | 19 | 100% |
| build.stack.noop | bazel | 34.2 s | 3.4 min | 0 | 12 | – |
| test.rust.crates | bazel | 2.3 s | 52.8 s | 0 | 22 | – |
| test.web.vitest.shards | bazel | 5.8 min | 89.0 min | 3 | 27 | – |
| check.clippy | bazel | 7.9 s | 116.9 s | 0 | 15 | – |
| build.workspace.noop | bazel | 9.8 min | 70.6 min | 0 | 20 | – |
| test.rust.workspace | bazel | 8.5 s | 70.4 s | 3 | 23 | – |
| run_local.fresh_instance | bazel | 26.6 s | 26.4 s | 0 | 21 | – |

Head to head (median wall of successful runs; n, commit and median 1-minute load per side):

| scenario | current | current, input fixed | bazel | bazel / current | bazel / fixed |
|---|---|---|---|---|---|
| build.stack.cold.nocache | 11.3 min <sub>n=1 ecbbe189ed3 load 157</sub> | – | 8.8 min <sub>n=1 3dcce4adafe load 27</sub> | 0.78× | – |
| build.stack.cold.cached | 5.4 min <sub>n=3 ecbbe189ed3 load 103</sub> | – | 36.1 s <sub>n=1 3dcce4adafe load 24</sub> | 0.11× | – |
| build.stack.noop | 99.7 s <sub>n=3 ecbbe189ed3 load 127</sub> | 2.8 s <sub>n=3 b64e564971c load 26</sub> | 0.8 s <sub>n=3 0988b3c0d57 load 22</sub> | 0.01× | 0.28× |
| build.stack.incr.leaf | 64.9 s <sub>n=3 ecbbe189ed3 load 83</sub> | 35.7 s <sub>n=3 b64e564971c load 39</sub> | 3.2 min <sub>n=1 72116b65e51 load 18</sub> | 2.92× | 5.31× |
| build.stack.incr.core | 4.9 min <sub>n=3 ecbbe189ed3 load 66</sub> | 2.3 min <sub>n=3 b64e564971c load 61</sub> | 7.4 min <sub>n=1 72116b65e51 load 17</sub> | 1.51× | 3.21× |
| run_local.fresh_instance | 2.3 min <sub>n=3 ecbbe189ed3 load 58</sub> | 33.3 s <sub>n=3 b64e564971c load 29</sub> | 24.1 s <sub>n=3 b160192f764 load 23</sub> | 0.17× | 0.72× |
| run_local.restart | 4.2 min <sub>n=3 ecbbe189ed3 load 111</sub> | – | 23.3 s <sub>n=3 b160192f764 load 20</sub> | 0.09× | – |
| run_local.rebuild.leaf | 2.4 min <sub>n=3 ecbbe189ed3 load 52</sub> | – | 3.0 min <sub>n=3 b160192f764 load 18</sub> | 1.28× | – |
| test.rust.crates | 4.1 s <sub>n=3 ecbbe189ed3 load 50</sub> | – | 0.8 s <sub>n=3 0988b3c0d57 load 22</sub> | 0.20× | – |
| test.rust.incr.core | 3.6 s <sub>n=3 ecbbe189ed3 load 55</sub> | – | 5.5 s <sub>n=1 72116b65e51 load 16</sub> | 1.53× | – |
| check.web.tsc | 20.8 s <sub>n=3 ecbbe189ed3 load 84</sub> | – | 20.0 s <sub>n=1 8bf9f035882 load 16</sub> | 0.96× | – |
| check.clippy | 44.9 s <sub>n=3 ecbbe189ed3 load 34</sub> | 36.0 s <sub>n=3 b64e564971c load 24</sub> | 1.2 s <sub>n=1 8cdbd82a819 load 17</sub> | 0.03× | 0.03× |
| fresh.stack_build | 6.8 min <sub>n=2 ecbbe189ed3 load 104</sub> | – | 35.9 s <sub>n=1 0fd37dd2616 load 20</sub> | 0.09× | – |
| fresh.run_local | 7.1 min <sub>n=1 ecbbe189ed3 load 48</sub> | – | 3.0 min <sub>n=1 0fd37dd2616 load 18</sub> | 0.41× | – |
| build.workspace.noop | 74.8 s <sub>n=3 ecbbe189ed3 load 68</sub> | – | 1.9 s <sub>n=1 8cdbd82a819 load 23</sub> | 0.03× | – |
| test.web.vitest.shards | 6.3 min **failed** <sub>n=3 b64e564971c load 24</sub> | – | 0.9 s **failed** <sub>n=1 8bf9f035882 load 17</sub> | 0.00× | – |
| check.web.lint | 20.3 s <sub>n=1 8bf9f035882 load 30</sub> | – | 13.9 s <sub>n=1 8bf9f035882 load 21</sub> | 0.69× | – |
| check.clippy.incr.core | 2.5 min <sub>n=1 08411e203ee load 10</sub> | – | 8.3 min <sub>n=1 8cdbd82a819 load 19</sub> | 3.28× | – |
| test.rust.crates.rerun (bazel) vs test.rust.crates (current)¹ | 4.1 s <sub>n=3 ecbbe189ed3 load 50</sub> | – | 1.2 s <sub>n=3 0988b3c0d57 load 16</sub> | 0.28× | – |
| test.web.vitest.shards.incr (bazel) vs test.web.vitest.shards (current)¹ | 6.3 min **failed** <sub>n=3 b64e564971c load 24</sub> | – | 4.6 min **failed** <sub>n=1 8bf9f035882 load 17</sub> | 0.73× | – |

¹ test.rust.crates.rerun (bazel) vs test.rust.crates (current): both run every test: nextest has no result cache, so its warm run is a rerun
¹ test.web.vitest.shards.incr (bazel) vs test.web.vitest.shards (current): both run all three shards: Vitest has no result cache, and Bazel's edit invalidates every shard

Scenarios with no current counterpart (bazel only): `test.rust.workspace`, `test.rust.workspace.rerun`.

Scenarios with no bazel counterpart (current only): `env.bun_install.noop`, `test.web.vitest`, `test.web.incr`, `check.fast`, `check.rust`, `check.rust.incr.core`, `check.full`, `fresh.worktree_add`, `fresh.devshell`, `fresh.bun_install`, `build.workspace.cold.nocache`, `build.workspace.cold.cached`, `test.rust.workspace.build`, `env.devshell`, `env.devshell.dirty`.

Disk footprint (latest record per tool):

| tool | path | on disk | apparent | commit |
|---|---|---|---|---|
| current | target | 62.3 GiB | 218.8 GiB | 1724622ef03 |
| current | node_modules_root | 1.5 GiB | 2.5 GiB | 1724622ef03 |
| current | node_modules_sdk | 0.0 GiB | 0.1 GiB | 1724622ef03 |
| current | node_modules_web | 0.0 GiB | 0.1 GiB | 1724622ef03 |
| current | local_deps_cache | 10.0 GiB | 32.3 GiB | 1724622ef03 |
| current | kache store (shared, `kache stats`) | 93.8 GiB | | 1724622ef03 |
| bazel | output_root_all_worktrees | 34.3 GiB | 112.3 GiB | 1724622ef03 |
| bazel | disk_cache | 40.1 GiB | 169.6 GiB | 1724622ef03 |
| bazel | repo_cache | 3.8 GiB | 7.0 GiB | 1724622ef03 |
| bazel | assembled_binaries | 6.3 GiB | 27.5 GiB | 1724622ef03 |
| bazel | this worktree's output base | 5.3 GiB | 14.6 GiB | 1724622ef03 |

Runs that never started (no measurement):

- `fresh.run_local` (current), session `20261206T045755Z-927061`, run 1: setup failed.

Left out of the tables (still in results.jsonl):

- `env.devshell`, session `20261206T045755Z-927061`, 3 runs: a harness commit landed between its runs, so runs 2–3 measured the first entry after a new commit (`nix develop` copies the tree), not an unchanged one; measured again in a later session.
- `run_local.fresh_instance` (bazel), session `20261206T123443Z-b338a1`, 2 runs: measured before assemble_local_stack.sh stopped re-linking every binary (a new hard link changes ctime, so each build re-hashed the whole stack, ~6 s) and stopped cquery from switching to the test profile; measured again in a later session.
- `run_local.restart` (bazel), session `20261206T123443Z-b338a1`, 1 runs: measured before assemble_local_stack.sh stopped re-linking every binary (a new hard link changes ctime, so each build re-hashed the whole stack, ~6 s) and stopped cquery from switching to the test profile; measured again in a later session.
- `run_local.rebuild.leaf` (bazel), session `20261206T123443Z-b338a1`, 1 runs: measured before assemble_local_stack.sh stopped re-linking every binary (a new hard link changes ctime, so each build re-hashed the whole stack, ~6 s) and stopped cquery from switching to the test profile; measured again in a later session.
- `check.clippy` (bazel), session `20261206T132040Z-6b7d2f`, 2 runs: `//...` failed in under a second: a local stack had left a root-owned Caddy data directory under infra/local/generated, which Bazel could not list; REPO.bazel now ignores that directory.
- `check.clippy.incr.core` (bazel), session `20261206T132040Z-6b7d2f`, 1 runs: `//...` failed in under a second: a local stack had left a root-owned Caddy data directory under infra/local/generated, which Bazel could not list; REPO.bazel now ignores that directory.
- `build.workspace.noop` (bazel), session `20261206T132040Z-6b7d2f`, 1 runs: `//...` failed in under a second: a local stack had left a root-owned Caddy data directory under infra/local/generated, which Bazel could not list; REPO.bazel now ignores that directory.
- `test.rust.workspace` (bazel), session `20261206T132040Z-6b7d2f`, 2 runs: `//...` failed in under a second: a local stack had left a root-owned Caddy data directory under infra/local/generated, which Bazel could not list; REPO.bazel now ignores that directory.
- `test.rust.workspace.rerun` (bazel), session `20261206T132040Z-6b7d2f`, 1 runs: `//...` failed in under a second: a local stack had left a root-owned Caddy data directory under infra/local/generated, which Bazel could not list; REPO.bazel now ignores that directory.
