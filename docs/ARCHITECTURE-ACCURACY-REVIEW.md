# Slovowiki Architecture, Guard, and Accuracy Review

Date: 2026-07-24  
Repository reviewed: `/Users/kisaczka/Desktop/code/slovowiki`  
Review type: read-only architectural and evaluation audit

## Executive summary

Slovowiki is not short on tests or defensive checks. The repository has a substantial
unit suite, multiple corpus validators, reproducibility checks, committed benchmark
artifacts, calibration checks, release-data manifests, and an exact fingerprint of
the exported forms API.

The main problem is that this safety is concentrated around preserving output bytes
while the core generation and evaluation boundaries remain comparatively loose:

1. The benchmark and the website use two materially different generation pipelines.
2. The long-lived “holdout” has been repeatedly inspected and used during rule
   selection, so it now functions as a validation set rather than a sealed test set.
3. Several apparent guards are compiled out, warning-only, fail-open, or too weak to
   prevent meaningful accuracy regressions.
4. Other guards are extremely sensitive and expensive, failing on every output change
   whether or not the change is incorrect.
5. `ConsensusConfig` is a 27-boolean experiment matrix embedded in production code.
6. Exporting, generation, reconciliation, API construction, rendering, and repository
   artifact updates are coupled in a very large orchestration function.
7. Committed metrics have already drifted: the current machine summary, README, and
   diagnostic reports contain different production accuracy numbers.

The recommended order is:

1. Make evaluation trustworthy.
2. Unify generation behind one engine.
3. Separate pure build logic from filesystem writing.
4. Replace byte-level and warning-only guards with semantic, mutation-proven gates.
5. Improve evidence selection and ranking before adding more handcrafted linguistic
   repair rules.

## Scope and verification

The review covered:

- the Rust module layout and largest modules;
- official-row and corpus/site generation;
- consensus configuration and experimental ablations;
- evaluation splits, metrics, calibration, and diagnostic reports;
- site export and form-record construction;
- CI, Pages, and data-release workflows;
- committed benchmark and methodology artifacts;
- README claims related to accuracy and testing.

No source files were changed as part of the review. The existing test suite was run:

```text
cargo test --release
243 passed; 0 failed; 0 ignored
```

This was an architecture and methodology review, not a full CI reproduction. The
full exporter and benchmark refresh commands were not run because they rewrite
committed repository artifacts.

## Repository shape

The repository contains approximately 39,221 lines of Rust. The largest modules are:

| Module | Lines |
|---|---:|
| `src/eval.rs` | 3,609 |
| `src/check.rs` | 2,909 |
| `src/forms.rs` | 2,190 |
| `src/site/navigation.rs` | 2,126 |
| `src/dump.rs` | 2,094 |
| `src/site/mod.rs` | 1,953 |
| `src/consensus.rs` | 1,864 |
| `src/site/english_api.rs` | 1,675 |
| `src/site/entries.rs` | 1,644 |
| `src/site/coverage.rs` | 1,437 |
| `src/site/special.rs` | 1,308 |
| `src/site/tests.rs` | 1,294 |

Large modules are not automatically defects, but the largest files cross multiple
responsibilities. In particular, `eval.rs`, `check.rs`, and `site/mod.rs` act as
subsystems rather than cohesive modules.

The source also contains roughly 217 references to historical issue numbers and 227
`Vn`/`Vn.n` version markers. Much of this is valuable design history, but embedding
old experiment results and migration narratives beside current code makes it hard to
distinguish present invariants from archaeological commentary. These decisions would
be easier to maintain as architecture decision records or generated experiment
reports.

## Current accuracy baseline

The current machine-readable summaries report:

| Metric | Value |
|---|---:|
| Official-row exact top-1 | 42.02% |
| Official-row normalized top-1 | 49.64% |
| Official-row normalized top-3 | 60.60% |
| Official-row normalized top-5 | 63.22% |
| Mean normalized edit distance | 0.2242 |
| Synonym-inclusive top-1 | 56.87% |
| Corpus-path exact top-1 | 58.95% |
| Corpus-path normalized top-1 | 62.84% |

Sources:

- `reports/candidate-generation-summary.json`
- `reports/synonym-summary.json`
- `reports/corpus-summary.json`

The official-row benchmark contains 16,300 entries. The corpus benchmark contains
7,400 entries for which a known Proto-Slavic ancestor or internationalism is
available. These results are not directly comparable because both the population and
the generation path differ.

The README still reports 41.65% exact top-1 and 55.8% synonym-inclusive accuracy,
while some diagnostic reports use 41.71%. This demonstrates that the existing
report-freshness checks cover only part of the published metric surface.

## Finding 1: two divergent generation pipelines

### Official-row pipeline

The official benchmark and the reusable generator call:

```text
src/pipeline.rs
  pipeline::generate
    -> pipeline::generate_oracle
      -> consensus::generate_oracle
      -> optional explicit/fuzzy Proto-Slavic link
      -> proto generation
      -> heuristic merge and ranking
```

Important characteristics:

- Proto-Slavic evidence is linked from the modern evidence.
- Proto candidates compete with consensus candidates.
- Inline thresholds such as `0.62` and `0.60` decide when a reconstruction
  outranks or is demoted below consensus.
- The function accepts `ConsensusConfig`, including production and experimental
  switches.
- An oracle-aware variant is in the same production-facing module, although comments
  state it is diagnostic only.

### Corpus/site pipeline

The site calls:

```text
src/site/mod.rs
  corpus::build_sets
  corpus::generate_set
    -> consensus::generate
    -> direct generation from the set's known ancestor
    -> insert ancestor candidate at score 0.99
```

Important differences:

- It bypasses `pipeline::generate`.
- For inherited words it treats a known ancestor as authoritative.
- It hardcodes the Proto-Slavic candidate score to `0.99`.
- It passes no stem class even though the official-row path supports
  stem-class-aware citation endings.
- It computes coverage-driven confidence separately.
- A comment records that every caller uses `ConsensusConfig::production()`.

The comment at `src/corpus.rs:513` is especially revealing: a previously ignored
configuration gate was wired only to make the parameter “honest,” while preserving
behavior because every caller supplies the same production configuration.

### Consequences

- A benchmark improvement may not affect the website.
- A website change may not be measured by the headline benchmark.
- Trace and candidate semantics can differ between consumers.
- Fixes have to be repeated or consciously excluded.
- Reported “production accuracy” is ambiguous.
- The configuration parameter suggests flexibility that the call graph does not
  actually use.

### Recommendation

Create one generation engine that accepts an evidence bundle:

```text
GenerationRequest
  meaning
  modern evidence
  optional known ancestor
  optional linkable proto index
  metadata
  generation profile
```

It should return:

```text
GenerationResult
  ranked candidates
  reconstruction
  structured stage trace
  ranking features
  calibrated probability
  diagnostics
```

The corpus path should express its known ancestor as stronger evidence to the same
engine, not perform a second generation and ranking implementation.

## Finding 2: the evaluation split is not a sealed test

The shared split is:

```rust
pub fn is_holdout_id(id: &str) -> bool {
    crate::fingerprint::fnv1a64(id).is_multiple_of(4)
}
```

This assigns approximately 25% of dictionary row IDs to the holdout. The methodology
reports every ladder rung on both dev and holdout, and production comments cite
improvements on both. This means the holdout has been repeatedly observed and used
to justify keeping rules.

The split is useful, but it should be renamed `validation`. It cannot provide a
credible final generalization estimate after repeated tuning.

The split also operates on row identity rather than linguistic family. Cognates,
derivatives, closely related senses, and shared Proto-Slavic roots can appear on both
sides. That can make results less independent and can overstate generalization.

### Recommendation

Use three data roles:

1. **Development:** freely inspected and used for implementation.
2. **Validation:** used for rule or model selection; the current hashed split can
   serve this role.
3. **Sealed test:** evaluated only for release decisions or periodically, not for
   everyday experiments.

Group splits by a stable linguistic unit such as Proto-Slavic root, derivational
family, or a conservative consonant-root/gloss cluster. Report both entry-weighted
and family-weighted metrics.

Create a separate small human-reviewed gold set that allows multiple acceptable
Interslavic lemmas. Exact agreement with one editorial dictionary choice is valuable
but is not a complete measure of linguistic correctness.

## Finding 3: guard behavior does not match guard names

### Release-compiled-out assertions

`src/eval.rs:2766` uses `debug_assert_eq!` to assert that the ablation ladder ends at
`ConsensusConfig::production()`. CI runs the evaluator with `cargo run --release`, so
this runtime assertion is compiled out.

A unit test also checks the same property, so the release assertion is redundant and
should be deleted rather than made more elaborate.

`src/check.rs:91` uses another `debug_assert!` to prevent official entry IDs from
colliding with the `1_000_000 + i` proposal-ID range. That invariant affects release
correctness and should not disappear in optimized builds. A typed identity scheme,
separate namespaces, or a checked builder would be safer than a numeric sentinel.

### Warning-only semantic failures

If an earlier rung outperforms production, `src/eval.rs:2774` prints a warning and
continues successfully.

The exporter counts Cyrillic generated display headwords and prints warnings at
`src/site/mod.rs:884` and `src/site/mod.rs:1065`. The full fingerprint may catch a
change against the current pinned dataset, but the underlying “generated headwords
must be Latin” invariant is not itself a hard semantic gate.

The translation probe is explicitly described in CI as a reported metric that always
succeeds on movement.

### Silent input substitution

`eval::run` loads the requested official input, counts rows with language cells, and
silently substitutes the bundled `DEFAULT_OFFICIAL` when fewer than 100 suitable rows
exist. It prints a note but later says the benchmark entries were loaded from the
original requested path.

This can cause a developer to believe a custom dataset was evaluated when the
headline actually came from the default dataset.

The command should instead:

- return a clear error explaining the required schema; or
- require an explicit `--fallback-official` option and report the effective source in
  structured output.

### Dead experiment residue

`src/pipeline.rs:115` computes `cons_branch_cov`, but the experimental condition that
used it was removed. The value is silenced with:

```rust
let _ = cons_branch_cov;
```

The associated historical experiment description occupies more code than the active
decision. Delete the value and move the rejected experiment to a report or ADR.

## Finding 4: accuracy acceptance policy is inconsistent

The evaluator documentation says that rules are retained on the primary metric,
exact top-1, and that retained rules do not regress it. The current methodology shows:

| Rule | Exact movement | Significance |
|---|---:|---:|
| `depleophony` | −0.01 pp, 0 fixed / 2 broken | p = 0.5000 |
| `synonym-alts` | +0.00 pp, 0 fixed / 0 broken | p = 1.0000 |
| `verb-class` | +0.04 pp, 11 fixed / 4 broken | p = 0.1185 |

These may have good secondary justifications:

- `depleophony` improves normalized accuracy.
- `synonym-alts` is designed to improve top-k rather than top-1.
- `verb-class` improves normalized accuracy.

The problem is not necessarily that they were retained. The problem is that the
stated policy and executable policy disagree.

### Recommendation

Define an explicit decision record for each change:

- primary objective affected;
- secondary metrics;
- fixed and broken examples;
- paired significance;
- validation-split movement;
- critical-slice movement;
- reason for accepting a tradeoff.

Rules can then be accepted under named policies such as:

- exact-top-1 improvement;
- normalized improvement with a bounded exact regression;
- top-k-only feature that provably cannot alter top-1;
- domain invariant required independently of aggregate accuracy.

The evaluator should enforce these categories rather than infer everything from one
ladder order.

## Finding 5: the CI accuracy floor is too permissive

Current production exact top-1 is approximately 42.02%. CI fails only below 39.5%.
Across 16,300 entries, this allows approximately 411 additional exact failures before
the gate triggers.

A single coarse floor also permits large regressions in important slices as long as
the total remains above the threshold.

### Recommendation

Commit a compact per-entry production baseline and compare predictions pairwise:

- number fixed;
- number broken;
- net movement;
- paired sign-test or bootstrap confidence;
- regressions by POS, evidence coverage, inherited/borrowed status, proto-link status,
  and frequency;
- examples for every broken high-confidence prediction.

Use a small explicit tolerance for expected nondeterministic or dataset movement.
Since the pipeline is intended to be deterministic, code-only changes should usually
have zero unexplained prediction movement.

Keep an absolute emergency floor, but do not use it as the main regression mechanism.

## Finding 6: expensive byte-level checks compensate for weak boundaries

CI currently:

1. exports the complete site;
2. runs three export validators;
3. hashes every file in the output tree;
4. exports the complete site again to the same directory;
5. hashes every file again;
6. compares the trees;
7. checks generated repository artifacts for drift.

The fingerprint module separately hashes the exact 569,538-record forms API surface
and requires a manual constant update after any legitimate change.

These checks provide real value:

- determinism matters for reproducible releases;
- the record differ gives a reviewable explanation of form changes;
- full-site validators catch cross-layer integration mistakes.

However, they are poorly targeted:

- byte differences are not equivalent to semantic regressions;
- any legitimate content or rendering change requires pin churn;
- a whole-tree second build is expensive;
- output stability is enforced more strongly than ranking quality;
- backward compatibility is not a stated requirement.

### Recommendation

Keep temporarily:

- one full export in required CI;
- domain validators;
- data-manifest verification;
- the record-level dump and differ;
- schema/router/wire-format tests where consumers depend on them.

Replace:

- the second full export with focused determinism tests for renderers, serializers,
  routing, ordering, and build metadata;
- the single forms fingerprint hard gate with a semantic artifact manifest reporting
  counts and categorized record changes;
- prose/report byte diffs with assertions against machine-readable metrics;
- exact frozen counts with invariants or bounded ranges unless the count itself is a
  product contract.

Move to scheduled/nightly CI:

- translation probes that never gate;
- broad diagnostic/oracle benchmarks;
- optional double-export reproducibility audits;
- expensive full-corpus exploratory reports.

## Finding 7: report freshness is partial and duplicated

CI refreshes and diffs selected files:

- aspect reports;
- synonym reports;
- corpus summary;
- candidate-generation reports;
- score and corpus calibration data.

It does not refresh every diagnostic report or the README metrics. Current committed
files demonstrate three different exact-accuracy values:

- 42.02% in the machine summary;
- 41.65% in the README;
- 41.71% in several diagnostic reports.

### Recommendation

Have one canonical machine-readable evaluation result. Generate:

- Markdown reports;
- the website metrics page;
- README snippets;
- release notes;
- comparison tables

from that result.

If a report is exploratory and not required for the product, stop committing it or
refresh it only through a documented analysis command. A freshness guard should not
exist merely to maintain copied prose.

## Finding 8: `ConsensusConfig` is an experiment matrix in production

`ConsensusConfig` has 27 boolean fields. Production and baseline manually initialize
every field. Rejected experiments remain represented as production-capable flags set
to false.

Problems:

- illegal combinations are easy to construct;
- dependencies between flags are implicit;
- adding a rule touches constructors, the evaluator, and conditional logic;
- production behavior is difficult to understand without reconstructing the entire
  matrix;
- configuration equality is being used as a proxy for pipeline identity;
- dead experiments remain in live types and branches.

### Recommendation

Replace the boolean bag with:

```text
GenerationProfile::Production
GenerationProfile::Baseline
GenerationProfile::Experiment(ExperimentPlan)
```

Production should be an explicit ordered stage list or a concrete pipeline type.
Experimental ablations should wrap or derive a stage plan in the evaluation module.
Rejected rules should not remain selectable through ordinary production APIs.

Where rules have dependencies, encode them structurally. For example, proto prefix
stripping is a proto-link strategy, not an unrelated top-level boolean.

## Finding 9: ranking thresholds and confidence are conflated

`pipeline.rs` embeds heuristic constants in candidate merging:

- demotion below link confidence `0.62`;
- promotion above confidence `0.60`;
- base score `0.58 + 0.40 * confidence`;
- relative offsets of `0.02` and `0.03`;
- final clamp to `[0.05, 0.98]`.

The resulting raw candidate score is converted directly into a confidence category.
Yet the methodology reports raw-score expected calibration error of 0.1855. A fitted
isotonic map reduces holdout ECE to 0.0108.

### Recommendation

Separate:

- `RankingScore`: only orders candidates;
- `MatchProbability`: calibrated estimate tied to a declared score domain;
- `ConfidenceBand`: derived from calibrated probability and an operating policy.

Make it impossible to construct a `MatchProbability` from an arbitrary float without
going through the correct calibrator.

Centralize ranking features and thresholds in one ranker. Longer term, fit a
deterministic and inspectable ranker over features such as:

- branch and language coverage;
- cluster agreement;
- representative centrality;
- proto-link confidence;
- descendant membership;
- form similarity;
- gloss overlap;
- explicit-etymology evidence;
- POS;
- borrowing/internationalism status;
- frequency;
- rule and evidence provenance.

The output can remain reproducible and versioned while avoiding additional nested
thresholds selected by hand.

## Finding 10: accuracy headroom is mostly selection and evidence

`reports/stage-attribution.md` assigns the 8,209 normalized misses as follows:

| Stage | Misses | Share |
|---|---:|---:|
| Cluster/vote | 2,726 | 33.2% |
| Merge/rank | 1,836 | 22.4% |
| Root absent | 1,792 | 21.8% |
| Normalize/representative | 1,191 | 14.5% |
| Endings | 496 | 6.0% |
| Proto rule | 133 | 1.6% |
| Repair | 35 | 0.4% |

The oracle diagnostics estimate:

- perfect cluster selection: about +4.47 pp exact;
- perfect representative selection: about +2.20 pp exact;
- perfect proto-link selection: about +2.63 pp exact;
- all three: about +9.36 pp exact.

Normalized top-3 is 60.60% while normalized top-1 is 49.64%, leaving almost 11
percentage points between choosing the first existing candidate and accepting one of
the top three.

### Recommendation

Prioritize:

1. root/cluster selection;
2. proto-link selection;
3. candidate ranking;
4. evidence coverage and sense alignment;
5. representative selection.

Do not prioritize additional spelling repair rules until these larger selection
errors are addressed. Repairs account for a small fraction of current misses and add
configuration and interaction complexity.

## Finding 11: export orchestration is too coupled

`site::export_corpus_impl`, from approximately `src/site/mod.rs:117` through the end
of the module, handles:

- loading default and parameterized caches;
- corpus set construction;
- candidate generation;
- official-surface matching;
- homograph suppression;
- confidence calibration;
- page IDs;
- HTML pages;
- navigation metadata;
- proposals;
- the committed `data/novel-words.tsv`;
- lemma and form records;
- false-friend notes;
- English API construction;
- aspect pairs;
- search suggestions;
- output fingerprinting;
- site metadata and final pages.

It receives paths for lemmas, official data, and output, but reads other inputs
through global defaults. A custom export can therefore combine explicit inputs with
implicit repository-state inputs.

It also writes `data/novel-words.tsv` outside the requested output directory. Export
is therefore not a pure build from inputs to an output tree.

### Recommendation

Introduce:

```text
InputSnapshot
  official data
  lemma corpus
  raw corpus
  proto index
  enrichment index
  calibrators
  curation
  build metadata
  source digests
```

Then:

```text
BuildPlan = build(InputSnapshot, BuildOptions)
write(BuildPlan, OutputDirectory)
```

Refreshing repository-owned artifacts should be a separate explicit command.

Suggested exporter components:

- `CorpusGenerator`
- `OfficialReconciler`
- `EntryIdentityAllocator`
- `LexiconBuilder`
- `SearchIndexBuilder`
- `PageRenderer`
- `ApiBuilder`
- `ArtifactWriter`

This division allows unit tests to operate on typed plans without creating hundreds
of thousands of files.

## Finding 12: form-record construction still has multiple owners

`check::build_index` constructs official and novel-word `FormRecord` values for CLI
verification.

The site exporter independently builds a larger form-record set containing:

- official entries;
- generated corpus entries;
- derivatives;
- raw internationalisms;
- site-specific identity and gloss information.

The recent exact export fingerprint guards the final site slice, but it does not
remove the duplication. Comments stating that there is one pipeline describe the
goal more than the implementation.

### Recommendation

Create one `LexiconSnapshot`/`FormIndexBuilder` that accepts all desired record sources
and emits:

- canonical records;
- lookup index;
- lemma suggestion rows;
- API shards;
- semantic counts and provenance.

The CLI checker and website should consume views of the same built data instead of
reconstructing overlapping subsets.

## Guard inventory and proposed disposition

| Current mechanism | Assessment | Proposed disposition |
|---|---|---|
| `cargo fmt --check` | Cheap, clear signal | Keep |
| Clippy with `-D warnings` | Useful production-code discipline | Keep; scope allows locally |
| `cargo test --release` | High value; 243 tests pass | Keep |
| Separate `cargo build --release` before clippy/test | Likely duplicate compilation unless release linking is a distinct contract | Remove or justify with a packaging test |
| Aspect export validator | Semantic cross-layer coverage | Keep |
| Linguistic logic validator | Semantic cross-layer coverage | Keep, gradually port core invariants into typed Rust tests |
| Author-tools validator | Browser/generated-artifact integration | Keep |
| Two complete exports plus all-file hashes | Proves whole-tree determinism, expensive and not correctness-specific | Move second export to scheduled CI; add focused determinism tests |
| Full form-record fingerprint pin | High sensitivity and useful differ, but freezes every legitimate change | Keep differ; replace hard pin with categorized semantic diff |
| Refit-and-diff calibrators | Valid freshness check for consumed artifacts | Keep until calibrators are generated in an explicit build/release step |
| Wall-clock grep | Brittle lexical policy | Replace with injected build metadata and API visibility |
| Translation probe that always succeeds | Telemetry, not a required guard | Move to scheduled CI or PR summary |
| Data manifest | Strong release-input provenance | Keep |
| Refresh changelog guard | Process policy; fail-open on fetch | Separate workflow or use reliable changed-file metadata |
| 39.5% exact floor | Too coarse; permits approximately 411 regressions | Replace with paired baseline and slice gates; retain only as emergency floor |
| Report rerun and byte diff | Useful only for canonical consumed artifacts | Generate prose from one canonical result; stop pinning exploratory reports |
| Release `debug_assert!` guards | Compiled out | Delete duplicates or replace release-critical ones with typed/runtime checks |
| Warning-only Cyrillic census | Detects but does not prevent semantic violation | Make a hard invariant in the build plan |

## Guard review methodology

Every retained guard should answer:

1. What concrete failure does it prevent?
2. Which production consumer would be harmed?
3. What minimal mutation demonstrates that the guard fails correctly?
4. Does another guard already catch the same mutation?
5. Is the failure semantic, structural, reproducibility-related, or merely process
   policy?
6. What is the guard's runtime and maintenance cost?
7. Who owns updating it when behavior changes intentionally?

Suggested registry fields:

```text
name
owner
invariant
scope
failure witness
mutation
cost
overlap
required vs scheduled
replacement plan
```

A check that survives the mutation it claims to detect is stale. A check that fails
on unrelated intentional changes is too broad. A check with no owner or stated
invariant should be removed or redefined.

## Target architecture

```text
                 ┌──────────────────┐
                 │  InputSnapshot   │
                 │ data + versions  │
                 │ hashes + config  │
                 └────────┬─────────┘
                          │
                 ┌────────▼─────────┐
                 │ EvidenceAssembler│
                 └────────┬─────────┘
                          │
                 ┌────────▼─────────────────────────┐
                 │ GenerationEngine                 │
                 │ sources → normalize → cluster    │
                 │ → reconstruct → rank → calibrate │
                 └────────┬─────────────────────────┘
                          │
                 ┌────────▼─────────┐
                 │GenerationResult  │
                 │candidates + trace│
                 │score + probability│
                 └───┬─────┬─────┬─┘
                     │     │     │
          ┌──────────▼┐ ┌──▼───┐ ┌▼───────────┐
          │ Evaluation│ │ Site │ │ Checker/API│
          └───────────┘ └──────┘ └────────────┘
```

Core rules should be pure and deterministic. Evaluation should consume actual
production traces, not reconstruct a parallel approximation of pipeline stages.
Oracle operations should exist only in evaluation-specific adapters.

## Phased implementation plan

### Phase 1: evaluation truth and low-risk guard cleanup

1. Remove or replace release-compiled-out correctness assertions.
2. Delete dead `cons_branch_cov` experiment residue.
3. Make custom evaluation input explicit and truthful.
4. Rename the current holdout to validation.
5. Define a grouped sealed-test manifest.
6. Make “production loses to an earlier rung” follow an explicit failure policy.
7. Replace the coarse floor with paired per-entry comparison and slice reporting.
8. Establish one canonical machine-readable metrics artifact.
9. Generate README and site metrics from it.
10. Add the guard registry and classify every CI step.

This phase should not change linguistic production behavior.

### Phase 2: one generation request and result

1. Introduce `GenerationRequest`, `EvidenceBundle`, and `GenerationResult`.
2. Wrap current official-row behavior without changing output.
3. Wrap current corpus behavior as an explicit evidence policy.
4. Move oracle-only behavior into evaluation code.
5. Add golden trace comparisons showing that the wrappers preserve current results.

### Phase 3: unify corpus and official generation

1. Model the corpus's known ancestor as evidence.
2. Centralize candidate merging and ranking.
3. Reconcile stem-class behavior.
4. Centralize reflexive handling, deduplication, confidence, and provenance.
5. Run paired diffs over both 16,300 official rows and 7,400 corpus rows.
6. Review every changed entry category before accepting the unified behavior.

### Phase 4: replace the boolean configuration

1. Define an explicit production stage plan.
2. Move ablations and rejected experiments into evaluation-only configuration.
3. Encode stage dependencies structurally.
4. Delete false production flags and historical conditional branches.
5. Move old measurements and issue narratives into ADRs or generated experiment
   reports.

### Phase 5: pure build plan and exporter decomposition

1. Load all inputs into `InputSnapshot`.
2. Build entries, records, search data, and reports in memory.
3. Return a typed `BuildPlan`.
4. Write only beneath the requested output directory.
5. Create a separate `refresh-artifacts` command for tracked data.
6. Use one form-index builder for site and CLI checker.
7. Replace whole-output fingerprints with semantic manifests and categorized diffs.

### Phase 6: accuracy improvement

1. Generate an error corpus from unified production traces.
2. Work on cluster/root selection first.
3. Improve proto-link ranking.
4. Improve top-1 candidate ranking using interpretable features.
5. Expand evidence only where a controlled experiment shows recoverable coverage.
6. Add human-reviewed acceptable-synonym gold data.
7. Evaluate selective accuracy: allow abstention/“needs review” at low probability.
8. Require paired results and critical-slice analysis for every accepted change.

## Accuracy metrics to retain and add

Retain:

- exact top-1;
- normalized top-1;
- normalized top-3/top-5;
- mean normalized edit distance;
- synonym-inclusive accuracy;
- ECE and Brier score;
- POS and branch-coverage slices.

Add:

- family-weighted accuracy;
- inherited versus borrowed;
- explicit versus fuzzy versus absent proto link;
- frequency bands;
- single-branch versus multi-branch evidence;
- top-1 conditional on calibrated probability;
- precision at fixed coverage;
- abstention/selective risk;
- per-stage candidate recall;
- human acceptability on the reviewed synonym set;
- paired fixed/broken counts for every release.

## Design principles for future checks

1. Prefer types and module boundaries over grep policies.
2. Prefer semantic manifests over hashes of entire output trees.
3. Prefer one canonical data owner over parity checks between duplicate builders.
4. Prefer paired behavioral diffs over broad absolute floors.
5. Distinguish telemetry from required gates.
6. Distinguish rank score from probability.
7. Treat a validation set as consumed once it influences a decision.
8. Keep historical reasoning, but outside active control-flow comments.
9. Preserve deterministic traces so every accuracy movement is explainable.
10. Add a guard only with a demonstrated failure witness.

## Recommended first pull request

The first implementation PR should be small and behavior-preserving:

1. Add the guard registry.
2. Remove the dead `cons_branch_cov` code.
3. Remove the redundant release `debug_assert_eq!`.
4. Replace the checker ID-offset `debug_assert!` with a non-colliding identity model.
5. Reject unsuitable custom evaluation input instead of substituting default data.
6. Rename the current holdout to validation in code and reports.
7. Add the grouped sealed-test manifest format without publishing test results.
8. Generate README metric values from the canonical summary.
9. Add a paired production regression report.
10. Document the acceptance policy for exact, normalized, and top-k-only changes.

After that, the next PR should introduce the common `GenerationRequest` and
`GenerationResult` types and wrap both existing pipelines without changing their
outputs.

## Final assessment

The repository's defensive work has caught real bugs and should not be discarded
indiscriminately. The issue is that guards have accumulated around symptoms:
duplicated pipelines, global inputs, multiple artifact owners, and ambiguous
evaluation policy.

The architectural goal is not “fewer checks” by itself. It is:

- fewer ways to produce the same data;
- fewer implicit inputs;
- one production generation path;
- one canonical evaluation result;
- hard failures for genuine semantic violations;
- lightweight checks for local invariants;
- scheduled diagnostics for non-gating telemetry;
- and accuracy decisions based on untouched, linguistically grouped evidence.

Once those boundaries exist, a large portion of the current guard surface can be
deleted safely while leaving Slovowiki both easier to change and more accurate.
