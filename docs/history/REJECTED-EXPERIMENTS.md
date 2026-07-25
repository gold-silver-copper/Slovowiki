# Rejected experiments (narratives moved out of live control flow)

Rejected `ConsensusConfig` rules are measured and reported automatically by the
evaluator (`reports/methodology.md`, "Rejected experiments"). This file holds
the longer narratives for rejected experiments that live *outside* the config
ladder, so live code can carry a one-line note instead of a paragraph.

## Proto-override demotion on strong consensus (`pipeline.rs`)

Experiment: in the proto-reconstruction merge, ALSO demote the reconstruction
below consensus when the consensus candidate is strong (branch coverage >= 3),
in addition to the existing weak-link demotion gate (link confidence < 0.62).

Result: rejected — regressed −0.47 pp exact top-1.

Why: a 3-branch consensus is often the *de-flavored* form of the same word,
and the confidently-linked reconstruction is exactly what supplies the flavored
letters the consensus guessed (język y/i, blago g/h). Demoting on consensus
strength therefore punished the reconstruction precisely where it was right.
The flavor-equivalence gate already handles the flavor/prothesis-only case, so
the extra demotion had no remaining correct role.

Residue removed: `cons_branch_cov` was computed and immediately discarded
(`let _ = cons_branch_cov;`) purely to anchor this narrative; the V15 audit
(docs/history/V15-AUDIT.json) flagged it as deletable with the comment
retained.
