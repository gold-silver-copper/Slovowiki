# First PR Prompt

Work in the Slovowiki repository and prepare the first architecture-improvement PR
described in `SLOVOWIKI_ARCHITECTURE_ACCURACY_REVIEW.md` (Phase 1 / "Recommended
first pull request").

Read `CONTRIBUTING.md` first — especially "Improving the engine (benchmark-gated)"
and "The lexical API and its invariants" — and follow its verification discipline.
(There is no `AGENTS.md` in this repository.)

## Goal

Create a behavior-preserving “evaluation trust and guard cleanup” PR. Improve the
truthfulness and enforceability of evaluation without changing production generation
results, candidate rankings, exported forms, or benchmark scores.

## Repository facts (verified 2026-07-24)

Use these anchors; re-verify line numbers before editing, they drift.

- `eval::run` is at `src/eval.rs:2691`. The silent fallback is at
  `src/eval.rs:2695–2706`: when fewer than 100 loaded rows have per-language
  cells, it loads `crate::DEFAULT_OFFICIAL` (`data/official-isv.csv`,
  `src/lib.rs:59`) instead, prints only an `eprintln!` note, then at
  `src/eval.rs:2711–2715` prints “Loaded … from {original path}” — the lie to fix.
- Dead experiment residue: `cons_branch_cov` at `src/pipeline.rs:115`, silenced
  by `let _ = cons_branch_cov;` at `src/pipeline.rs:131`, with the rejected
  −0.47 pp experiment narrative in the comment above it.
- Redundant release assertion: `debug_assert_eq!` at `src/eval.rs:2766` asserts
  the ladder ends at `ConsensusConfig::production()`. The same invariant is
  covered by the unit test `ladder_ends_at_production` (`src/eval.rs:3594`) and,
  in release mode, by the CI “Accuracy regression floor” step, which fails if the
  last summary run’s name does not end with `(production)`.
- ID-offset assertion: `debug_assert!(entries.len() < 1_000_000, …)` at
  `src/check.rs:91` guards the **novel-row** ID offset `1_000_000 + i` used at
  `src/check.rs:189` in `check::build_index` (the review calls this the
  “proposal-ID boundary” — the code comment says novel-row offset; the site
  export builds this index too, per the comment near `src/check.rs:180`).
- Warning-only production regression: `src/eval.rs:2774–2785` prints `WARNING:`
  when an earlier retained rung outscores the shipped production rung, then
  continues successfully.
- The split predicate is `is_holdout_id` at `src/eval.rs:3168`
  (`fnv1a64(id).is_multiple_of(4)`), shared by evaluate, derive-eval, and
  calibration. “holdout” also appears in: `reports/predictions.csv` (a `holdout`
  column header), `reports/methodology.md`, `reports/derivation-report.md`,
  `data/score-calibration.json` and `data/corpus-calibration.json` (a
  `holdout_ece` key), `CONTRIBUTING.md`, and live source in `src/` (eval,
  derive, derive_eval, model, calibrate, consensus, forms, main, site/*).
- Canonical metrics (from `reports/candidate-generation-summary.json`, last run
  `+stem-class-endings (production)`, n = 16,300): exact top-1 **42.02%**,
  normalized top-1 **49.64%**, top-3 **60.60%**, top-5 **63.22%**, mean
  normalized edit distance **0.2242**. Synonym-inclusive top-1 is 56.87%
  (`reports/synonym-summary.json`); corpus-path exact/normalized top-1 are
  58.95% / 62.84% (`reports/corpus-summary.json`).
- Stale README values: `README.md:105` says 41.65% exact top-1 (with a 95% CI
  40.9–42.4) and `README.md:121` says 55.8% synonym-inclusive. Some diagnostic
  reports say 41.71%. No CI step currently checks README numbers.
- The CI floor step already reruns `cargo run --release -- evaluate` and
  `git diff --exit-code`s: `data/score-calibration.json`,
  `reports/candidate-generation-report.md`, `reports/candidate-generation-summary.json`,
  `reports/methodology.md`, `reports/predictions.csv`, `reports/regressions.csv`,
  `reports/improvements.csv`, `reports/errors-sample.csv`. Any terminology change
  in evaluator output must therefore land together with regenerated committed
  reports, or CI fails.

## Required changes

### 1. Make custom evaluation input truthful

- Remove the implicit fallback in `eval::run` from a supplied dataset to
  `DEFAULT_OFFICIAL`.
- If the supplied input lacks enough per-language translation cells for the
  consensus benchmark, return a clear error (`Err`, nonzero exit) instead.
- The error must name the effective path, the observed usable-row count, the
  required input characteristics (per-language translation cells; the current
  suitability bar is ≥ 100 such rows), and the regeneration/usage command.
- Never print that data came from one path after actually loading another.
- Behavior when invoked with the default path must be unchanged.
- Extract the input-resolution/suitability decision into a small pure function so
  it can be unit-tested without running the benchmark; add focused tests for a
  valid input and an unsuitable one.

### 2. Remove stale or ineffective guards

- Delete the unused `cons_branch_cov` calculation and `let _ = cons_branch_cov`
  in `src/pipeline.rs`. Per the house style in `CONTRIBUTING.md` (rejected
  experiments are recorded honestly), keep a one-line rejection note with the
  measured delta; move the long narrative into `docs/history/` or the rejected-
  experiments report rather than live control flow.
- Remove the release-mode `debug_assert_eq!` at `src/eval.rs:2766`; the
  `ladder_ends_at_production` test and the CI floor’s production-rung name check
  already enforce the invariant in both build modes.
- Replace the checker’s magic `1_000_000` novel-row ID boundary and its
  release-compiled-out `debug_assert!` with a collision-free allocation derived
  from the actual official-entry range (e.g. offset = official count, or a typed
  ID namespace). Add a regression test proving official and novel-row identities
  cannot collide regardless of entry count. Remember the site export builds the
  same index — keep both callers correct.
- Do not weaken any real semantic invariant.

### 3. Make production regression detection executable

- If the shipped production rung has lower exact top-1 accuracy than any earlier
  retained rung, `eval::run` must return an error (nonzero exit) rather than
  merely printing the warning at `src/eval.rs:2774`. The CI floor step runs the
  evaluator under `set -euo pipefail`, so no CI change is needed for this to gate.
- Keep the existing `1e-6` epsilon (or an equivalent explicit tolerance) so
  floating-point ties do not trip the gate.
- Extract the comparison into a small testable function and cover it with
  synthetic passing and failing cases.
- Keep the existing production configuration and ladder behavior unchanged.
- Document (in the methodology output or a doc) that individual rules may be
  retained for exact, normalized, top-k, or domain-invariant reasons, but the
  final shipped production rung may not lose to an earlier retained rung on the
  declared headline metric.

### 4. Rename the consumed holdout to validation

- Rename `is_holdout_id` to `is_validation_id` and the holdout terminology in
  live code, evaluator output, generated reports, and generated artifacts —
  including the `holdout` column header in `reports/predictions.csv` and the
  `holdout_ece` keys in `data/score-calibration.json` /
  `data/corpus-calibration.json` (update writer and every reader together).
- Do NOT rename inside `docs/history/` — those are frozen archives.
- Preserve the current hash function (`fnv1a64`), modulus (`is_multiple_of(4)`),
  and entry assignment exactly; this PR must not alter the split or any metric
  value. In regenerated artifacts, only terminology may differ: predictions.csv
  data rows byte-identical, calibration JSON values bit-identical apart from the
  renamed key.
- Regenerate every committed report the CI floor step diffs (list above), plus
  the calibration freshness guards’ artifacts, in the same commit as the rename.
- Update methodology text (and the split predicate’s doc comment) to state that
  this split has been repeatedly observed during rule selection and is therefore
  a validation set. Update `CONTRIBUTING.md` where it describes the dev/holdout
  discipline.
- Add a short design section describing the future sealed test set: grouped by
  etymological/root family, not exposed during normal experiments. Do not invent
  or populate a sealed dataset in this PR.

### 5. Establish one public metric source

- Treat `reports/candidate-generation-summary.json` (plus
  `reports/synonym-summary.json` and `reports/corpus-summary.json` where
  applicable) as the canonical metric sources.
- Update the stale README numbers (41.65% → 42.02%, 55.8% → 56.87%, and any
  other drifted values, including the 95% CI if kept) to the current canonical
  values.
- Add a deterministic check or generator that prevents README metric values from
  drifting again — e.g. marked snippet regions regenerated from the summary
  JSONs, verified by a test or by extending the existing “Benchmark report
  freshness” / floor CI steps. Avoid maintaining another hand-copied set of
  constants.
- Do not change the measured values.

### 6. Add a guard registry

Create `docs/GUARD-REGISTRY.md` covering every required step in
`.github/workflows/ci.yml`. As of this writing the steps are: Format, Build,
Clippy, Test, Aspect-pair benchmark and frozen-manifest guard, Aspect
production-export guard, Corpus-calibration freshness guard, Wall-clock ban
(SOURCE_DATE_EPOCH discipline), Benchmark report freshness (synonym + corpus
summaries), Inflection full-corpus guard, Translation probe (reported metric),
Verify data manifest, Refresh changelog guard, Accuracy regression floor.
Enumerate from the live file; also note `pages.yml` and `data-release.yml`
briefly.

For each guard record:

- invariant protected;
- failure witness (the minimal mutation that would trip it);
- required versus diagnostic status;
- approximate cost;
- overlap with other checks;
- current disposition: keep, replace, move to scheduled CI, or investigate;
- owner/module.

This PR should document proposed future removals but should not broadly delete CI
coverage. Only remove a CI step if it is conclusively redundant and the replacement
is already present and verified.

## Constraints

- No production linguistic behavior changes.
- No changes to candidate ordering, exported forms, calibration values, or dataset
  contents (a renamed JSON key with identical values is the only permitted
  artifact-shape change).
- No generation-pipeline unification yet.
- No new ranking rules or thresholds.
- No broad exporter refactor.
- Backward compatibility and breaking semver are not concerns, but keep this PR
  narrowly reviewable.
- Do not silently regenerate or accept changed benchmark predictions: regenerated
  reports may differ only in the renamed terminology, never in values or row
  content.
- If the working tree contains uncommitted changes when you start, they belong to
  other in-flight work — preserve them and keep them out of this PR’s commits.

## Verification

At minimum:

- Run `cargo fmt --check`.
- Run `cargo clippy --release --all-targets -- -D warnings`.
- Run `cargo test --release` (243 tests passed at review time; expect that plus
  your additions).
- Run `cargo run --release -- evaluate` and confirm every numeric production
  metric is unchanged (exact 42.02%, normalized 49.64%, top-3 60.60%, top-5
  63.22%, edit 0.2242).
- Diff `reports/predictions.csv` before and after: data rows byte-identical; only
  the `holdout` header cell may change.
- Diff the calibration JSONs: values bit-identical apart from the renamed key.
- Run the affected repository CI step bodies locally (at least the Accuracy
  regression floor, Benchmark report freshness, and calibration freshness steps).
- Run a full default export (`cargo run --release -- export --out site`) and its
  semantic validators if feasible.
- Confirm the pinned forms fingerprint (`src/fingerprint.rs`) remains unchanged —
  `cargo test --release` covers it.
- Inspect the full diff against the base branch, including staged, unstaged, and
  untracked files.
- Have a fresh independent reviewer inspect the complete diff for correctness,
  regression risk, evaluation leakage, misleading documentation, and missing
  tests.
- Address every confirmed finding and rerun affected checks.
- Inspect required GitHub CI and unresolved review threads after publishing.

## Deliverable

- Branch from the current checkout’s HEAD. If `agent/v15-provable-refactor` has
  been merged to `master`, open the PR against `master`; otherwise open it
  against `agent/v15-provable-refactor`, so the PR diff contains only this
  work (the checkout is ~25 commits ahead of `master`).
- Suggested PR title: `Make evaluation guards truthful and enforceable`
- Include a PR description covering:
  - ineffective guards removed or replaced;
  - why “holdout” is now called “validation”;
  - proof that production predictions and metrics did not change (before/after
    diff evidence);
  - verification commands and results;
  - CI/review state;
  - deferred work, especially the sealed grouped test set and
    generation-pipeline unification.
- Commit intentionally, push the branch, and open the PR after local verification
  and independent review.
- Do not merge the PR.
