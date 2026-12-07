# pptx_engine fidelity loop (crates/engines/pptx/pptx_engine/tests/corpus/README.md).
# Everything is written under PPTX_WORK (default $TMPDIR/pptx-fidelity), outside
# the repository: refs/, report/, roundtrip/, fonts.conf and scoreboard.md.
# LibreOffice is the pinned 24.2.7.2 from scripts/with_libreoffice.sh.
# Recipes run from the repository root.

set working-directory := '../..'
set positional-arguments

pptx_work := env_var_or_default("PPTX_WORK", env_var_or_default("TMPDIR", "/tmp") / "pptx-fidelity")
pptx_jobs := env_var_or_default("PPTX_JOBS", "4")
pptx_corpus := env_var_or_default("CARGO_TARGET_DIR", "target") / "release/pptx_corpus"
pptx_scripts := "crates/engines/pptx/pptx_engine/scripts"

# Build the pptx_corpus CLI (release).
cli:
    mj --name pptx-cli -- cargo build --release -p pptx_native_engine --features cli --bin pptx_corpus

# Render LibreOffice reference PNGs for the corpus (unchanged decks are skipped).
refs: cli
    mkdir -p "{{ pptx_work }}"
    "{{ pptx_corpus }}" fontconfig --out "{{ pptx_work }}/fonts.conf"
    mj --name pptx-refs -- {{ pptx_scripts }}/with_libreoffice.sh python3 {{ pptx_scripts }}/render_references.py "{{ pptx_work }}/refs" crates/engines/pptx/pptx_engine/tests/corpus/generated/*.pptx crates/engines/pptx/pptx_engine/tests/corpus/wild/*.pptx --jobs {{ pptx_jobs }} --fontconfig "{{ pptx_work }}/fonts.conf"

# Score the corpus against the references; extra arguments go to `pptx_corpus score` (e.g. --update).
score *args: cli
    mj --name pptx-score -- "{{ pptx_corpus }}" score --refs "{{ pptx_work }}/refs" --out "{{ pptx_work }}/report" "$@"

# Edit, save, and undo every deck, and check LibreOffice opens each edited deck.
roundtrip: cli
    mj --name pptx-roundtrip -- {{ pptx_scripts }}/with_libreoffice.sh "{{ pptx_corpus }}" roundtrip --out "{{ pptx_work }}/roundtrip" --libreoffice

# References, score, round-trip, the M4 benchmark, then a row in PPTX_WORK/scoreboard.md. Fails if score, round-trip, or the row fails.
loop: refs
    #!/usr/bin/env bash
    set -uo pipefail
    work="{{ pptx_work }}"
    rm -f "$work/report/scores.json"
    mj --name pptx-score -- "{{ pptx_corpus }}" score --refs "$work/refs" --out "$work/report" | tee "$work/score.log"
    score=${PIPESTATUS[0]}
    mj --name pptx-roundtrip -- {{ pptx_scripts }}/with_libreoffice.sh "{{ pptx_corpus }}" roundtrip --out "$work/roundtrip" --libreoffice | tee "$work/roundtrip.log"
    roundtrip=${PIPESTATUS[0]}
    rm -f "$work/bench.json"
    mj --name pptx-bench -- "{{ pptx_corpus }}" bench --runs 3 --out "$work/bench.json" | tee "$work/bench.log"
    python3 {{ pptx_scripts }}/scoreboard.py "$work/scoreboard.md" --scores "$work/report/scores.json" --score-exit "$score" --roundtrip-log "$work/roundtrip.log" --roundtrip-exit "$roundtrip" --bench "$work/bench.json" || exit 1
    echo "scoreboard: $work/scoreboard.md, report: $work/report/report.html"
    [ "$score" -eq 0 ] && [ "$roundtrip" -eq 0 ]
