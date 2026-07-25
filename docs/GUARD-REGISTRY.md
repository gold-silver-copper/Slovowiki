# Guard registry

Every required CI step, what it actually protects, and what would prove it
working (V15.2 item 6; methodology in
`SLOVOWIKI_ARCHITECTURE_ACCURACY_REVIEW`-style guard review: a check that
survives the mutation it claims to detect is stale; a check that fails on
unrelated intentional changes is too broad; a check with no owner or stated
invariant should be removed or redefined).

Legend:

- **Failure witness** — the minimal mutation that must make the guard fail.
  If that mutation passes, the guard is broken.
- **Status** — `required` (merge-blocking in `.github/workflows/ci.yml`) or
  `diagnostic` (reported, never gates).
- **Cost** — approximate wall-clock on CI hardware, dominated cost named.
- **Disposition** — `keep` / `replace` / `move to scheduled CI` /
  `investigate`. Dispositions other than `keep` are *proposals recorded
  here*; this registry deliberately does not delete CI coverage itself. A
  step may be removed only when it is conclusively redundant and its
  replacement is already present and verified.

## `.github/workflows/ci.yml` (required, every push/PR)

### 1. Format (`cargo fmt --check`)

- **Invariant:** one canonical source formatting; diffs carry no formatting
  noise.
- **Failure witness:** re-indent any function; the step fails.
- **Status:** required. **Cost:** seconds.
- **Overlap:** none.
- **Disposition:** keep.
- **Owner:** whole crate.

### 2. Build (`cargo build --release`)

- **Invariant:** the release profile compiles on a clean runner.
- **Failure witness:** any compile error.
- **Status:** required. **Cost:** minutes (cold), cached otherwise.
- **Overlap:** high — `clippy --release --all-targets` and
  `cargo test --release` each compile the same profile; with the shared
  cargo cache the extra step costs little, but as a *guard* it is fully
  subsumed.
- **Disposition:** investigate — remove or justify with a packaging/link
  contract the other steps don't exercise (review finding: likely duplicate
  compilation).
- **Owner:** whole crate.

### 3. Clippy (`cargo clippy --release --all-targets -- -D warnings`)

- **Invariant:** zero-warning production code, including the strict
  unwrap/panic lint policy (V15 item 7).
- **Failure witness:** introduce an `unwrap()` in production code.
- **Status:** required. **Cost:** ~1 min cached.
- **Overlap:** none (lints only here).
- **Disposition:** keep.
- **Owner:** whole crate.

### 4. Test (`cargo test --release`)

- **Invariant:** the entire unit/integration suite, including: ladder shape
  (`ladder_ends_at_production`), the evaluate input-suitability refusal
  (`benchmark_input_suitability_is_explicit`), the production regression
  gate (`production_regression_gate_fires_and_holds`), novel/official ID
  disjointness (`novel_ids_cannot_collide_with_official_ids`), README
  metric agreement with the canonical summaries
  (`readme_metrics_are_current`), and the committed data manifest
  (`committed_manifest_matches_tree`). The forms-record fingerprint pin is
  NOT here — it is enforced inside the export path
  (`fingerprint::verify_export_records`, exercised by step 6).
- **Failure witness:** flip any pinned constant (README metric, manifest
  hash) or break any covered behavior.
- **Status:** required. **Cost:** ~2–4 min.
- **Overlap:** the manifest test overlaps step 12 (same check, in-process).
- **Disposition:** keep.
- **Owner:** whole crate.

### 5. Aspect-pair benchmark and frozen-manifest guard (`aspect-eval` + diff)

- **Invariant:** the committed aspect reports match a fresh run — the
  ipf↔pf benchmark's frozen pair inventory and scores cannot silently
  drift against the code.
- **Failure witness:** change aspect-pair generation without refreshing
  `reports/aspect-pairs.{md,tsv}`.
- **Status:** required. **Cost:** ~1 min.
- **Overlap:** none for aspect artifacts.
- **Disposition:** keep.
- **Owner:** `src/aspect.rs`, `eval::run_aspect_eval`.

### 6. Aspect production-export guard (full export ×2 + 3 validators + tree hash)

- **Invariant(s):** (a) a full export succeeds from the committed inputs —
  which includes the forms-record fingerprint pin
  (`fingerprint::verify_export_records` runs inside the export);
  (b) three semantic validators pass over the real output tree
  (aspect pairs, linguistic logic, author tools); (c) two consecutive
  exports are byte-identical (determinism); (d) the export leaves
  `data/novel-words.tsv` and `data/score-calibration.json` unchanged
  (repo-artifact stability).
- **Failure witness:** (a) any export panic, or any change to the exported
  form-record surface without updating the pin; (b) e.g. an aspect pair
  rendered inconsistently between page and API; (c) any wall-clock or
  iteration-order leak into output bytes; (d) an export that rewrites a
  committed artifact.
- **Status:** required. **Cost:** the most expensive step — two complete
  site exports plus hashing every output file.
- **Overlap:** determinism partially overlaps the wall-clock ban (step 8);
  the validators overlap nothing.
- **Disposition:** keep the first export + validators + artifact-stability
  diff; **move the second export + whole-tree hash comparison to scheduled
  CI** once focused determinism tests (renderers, serializers, ordering,
  build metadata) exist — byte-identity of ~10⁵ files is a blunt and
  expensive proxy (review finding 6). Not removed in this PR: the focused
  replacement does not exist yet.
- **Owner:** `site::export_corpus_impl` and validators under `tools/`.

### 7. Corpus-calibration freshness guard (`corpus-eval --fit` + diff)

- **Invariant:** the committed `data/corpus-calibration.json` matches a
  fresh fit — the one committed artifact that could silently drift against
  `corpus::build_sets`.
- **Failure witness:** change corpus set construction without refitting.
- **Status:** required. **Cost:** ~1 min.
- **Overlap:** none.
- **Disposition:** keep until calibrators move into an explicit
  build/release step.
- **Owner:** `src/calibrate.rs`, `eval::run_corpus_eval`.

### 8. Wall-clock ban (SOURCE_DATE_EPOCH discipline)

- **Invariant:** no wall-clock API in output-producing paths (`src/`,
  `tools/`); `SOURCE_DATE_EPOCH`/git metadata are the only time inputs.
  Fails closed: a broken grep pattern fails the step (V15.1 item 5).
- **Failure witness:** add `SystemTime::now()` anywhere in `src/`.
- **Status:** required. **Cost:** seconds.
- **Overlap:** the double-export determinism (step 6) would catch a
  time-dependent output too, but only where bytes differ within one CI run;
  the grep also catches comments/strings (accepted bluntness).
- **Disposition:** replace eventually with injected build metadata + API
  visibility (a lexical policy is brittle); keep until then.
- **Owner:** repository-wide policy.

### 9. Benchmark report freshness (synonym + corpus summaries)

- **Invariant:** committed `reports/synonym-summary.json`,
  `reports/synonym-accuracy.md`, `reports/corpus-summary.json` match a
  fresh run — the metrics page and README generator read these committed
  copies.
- **Failure witness:** change synonym crediting or corpus scoring without
  refreshing the reports.
- **Status:** required. **Cost:** ~2 min.
- **Overlap:** none for these artifacts; the same pattern as steps 5/7/14.
- **Disposition:** keep. The known gap this section used to record
  (`derivation-report.md` and `multiword-aspect.md` committed with no
  freshness guard) is **closed by step 15**, which also showed the gap was
  wider than two files — see there.
- **Owner:** `eval::run_synonym_eval`, `eval::run_corpus_eval`.

### 10. Inflection full-corpus guard (`inflect-eval`)

- **Invariant:** the paradigm struct path (site tables, forms API) agrees
  with the panic-guarded cell getters on every official lemma; RULE_SPEC §3
  grammar invariants hold corpus-wide.
- **Failure witness:** a paradigm cell rendered differently by the two
  paths.
- **Status:** required. **Cost:** ~1 min.
- **Overlap:** unit tests cover samples; this is the exhaustive sweep.
- **Disposition:** keep.
- **Owner:** `src/forms.rs`, `src/inflect_eval.rs`.

### 11. Translation probe (reported metric)

- **Invariant:** none — explicitly telemetry. Prints verified /
  generated-only / miss counts against a recorded baseline and always
  succeeds on movement.
- **Failure witness:** none exists by design (that is the point of
  recording it here: it *looks* like a guard in the step list but gates
  nothing).
- **Status:** diagnostic. **Cost:** ~1 min (reuses step 6's export tree).
- **Overlap:** n/a.
- **Disposition:** move to scheduled CI or a PR-comment summary; it spends
  required-lane minutes without gating.
- **Owner:** `site::run_translation_probe`.

### 12. Verify data manifest (`data-manifest`)

- **Invariant:** every consumed data artifact matches
  `data/MANIFEST.json` (bytes + sha256) — release-input provenance.
- **Failure witness:** edit any byte of `data/official-isv.csv`.
- **Status:** required. **Cost:** seconds.
- **Overlap:** duplicated in-process by
  `release::tests::committed_manifest_matches_tree` (step 4); harmless
  belt-and-suspenders for the release path.
- **Disposition:** keep.
- **Owner:** `src/release.rs`.

### 13. Refresh changelog guard (PR-only)

- **Invariant:** process policy — a change to `data/official-isv.csv` must
  carry a `data/refresh-changelog.md` entry. Warns-and-skips if the base
  fetch fails (the manifest step still hard-fails real drift).
- **Failure witness:** a PR changing the official CSV without a changelog
  entry.
- **Status:** required (PR events). **Cost:** seconds.
- **Overlap:** none (policy, not correctness).
- **Disposition:** keep; it is fail-open only on infrastructure failure,
  by documented intent.
- **Owner:** data-refresh process (`docs/DATA-REFRESH.md`).

### 14. Accuracy regression floor (exact top-1 ≥ 39.5%) + evaluator freshness

- **Invariant(s):** (a) `evaluate` completes — which now includes the
  executable regression gate: the run *exits nonzero* if the shipped
  production rung loses to any earlier retained rung on exact top-1
  (V15.2 item 3). (The unsuitable-input refusal of V15.2 item 1 is NOT
  exercised here — this step always runs the default input; that refusal
  is covered by the unit tests in step 4.) (b) the ladder's last rung is
  the production config (name marker asserted, not trusted positionally);
  (c) headline exact top-1 ≥ 39.5%; (d) the committed evaluator outputs
  match the fresh run: `data/score-calibration.json`,
  `reports/candidate-generation-report.md`,
  `reports/candidate-generation-summary.json`, `reports/methodology.md`,
  `reports/predictions.csv`, `reports/regressions.csv`,
  `reports/improvements.csv`, `reports/errors-sample.csv`.
- **Failure witness:** (a) reorder the ladder so an earlier rung wins;
  (b) append a non-production rung; (c) any change costing ≳2.5 pp exact;
  (d) change scoring without committing regenerated reports.
- **Status:** required. **Cost:** ~2–3 min.
- **Overlap:** (b) also unit-tested (`ladder_ends_at_production`).
- **Disposition:** keep, but the 39.5% floor is an *emergency* floor only:
  at 42.02% over 16,300 entries it tolerates ~411 net exact regressions.
  The real regression mechanism should become a paired per-entry
  comparison against a committed baseline (fixed/broken counts, slice
  gates) — deferred; `reports/predictions.csv` is committed and diffed by
  (d), which already surfaces every changed prediction row in review.
- **Owner:** `eval::run`, ladder in `src/eval.rs`.

### 15. Diagnostic report freshness guard

- **Invariant:** every committed file in `reports/` matches a fresh run of
  the generator that owns it (`docs/PIPELINE.md` maps report → command),
  with two documented exceptions below.
- **Failure witness:** change any diagnostic evaluator and commit without
  re-running it — proven by planting a value in a committed report, which
  fails the step with the offending diff.
- **Status:** required. **Cost:** ~50s (ten generators, all diagnostic-only).
- **Overlap:** steps 5/7/9/14 diff their own artifacts first and fail with
  more specific messages; this step is the catch-all backstop that runs
  last.
- **Disposition:** keep. **Why it exists:** every other freshness step
  diffs a *hand-listed* set of paths, so a committed report nobody added to
  a list was never checked. 13 of the 25 files in `reports/` were named
  nowhere in `ci.yml`, and seven were measurably stale on master
  (`audit-misses.csv`, `stage-attribution.md`, `oracle-ladder.md`,
  `cluster-selection.md`, `rep-selection.md`, `evidence-growth.md`,
  `multiword-aspect.md`). §9 recorded only two of them, so the registry
  itself understated the gap. The final check is therefore a **sweep over
  `reports/`, not a list** — a newly added report is covered the day it is
  committed, not the day someone remembers this file.
- **Exceptions (deliberate, not oversights):**
  - `search-performance.md` — written by `make search-perf`, a Node harness
    needing a prior `export`; embeds Node-measured median timings and a
    `git rev-parse --short HEAD` label, so it can never pass a byte diff.
    Refreshed manually per `docs/PIPELINE.md`.
  - `translation-probe.md` — a reported metric, **never a gate** (V13 item
    3). Gating it here would silently overturn that decision, so drift is
    surfaced as a `::warning::` and the file is restored.
- **Owner:** `eval::{run_audit, run_oracle, run_select_eval, run_rep_eval,
  run_evidence_eval, run_multiword_eval, run_proto_engine}`,
  `derive_eval::run_eval`, `check::run_eval`.

## Other workflows (context, not required PR gates)

- **`pages.yml` (Deploy GitHub Pages):** rebuilds `export` on master pushes
  and publishes `site/`. Deployment, not a guard; correctness relies on the
  ci.yml gates having passed.
- **`data-release.yml` (Data release verification):** verifies a tagged
  tree's manifest before publishing a data release — the release-side twin
  of step 12.

## Maintenance rules

1. A new required step must arrive with its failure witness written here.
2. A step whose witness can no longer fail (dead knob, compiled-out assert,
   always-green probe) is stale: delete it or make it fail, and update this
   file in the same PR.
3. Terminology: the seeded 25% evaluation split is the **validation split**
   (consumed by rule selection); nothing in CI may call it a holdout/test
   set. The sealed family-grouped test set (design in
   `reports/methodology.md`) does not exist yet and has no guard.
