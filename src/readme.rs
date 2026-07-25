//! README metric snippets generated from the canonical machine-readable
//! summaries (V15.2 item 5). The repository's public accuracy claims had
//! drifted three ways (README 41.65%, diagnostic reports 41.71%, machine
//! summary 42.02%) because README numbers were hand-copied. Now the numbers
//! between `<!-- metrics:NAME -->` … `<!-- /metrics -->` markers are rendered
//! from `reports/candidate-generation-summary.json`,
//! `reports/synonym-summary.json`, and `reports/corpus-summary.json` — the
//! single metric sources — by `cargo run --release -- readme-metrics`, and
//! the `readme_metrics_are_current` test fails whenever the committed README
//! disagrees with a re-render (so `cargo test --release`, already required
//! in CI, is the drift guard).

use anyhow::{Context, Result};
use std::path::Path;

const SUMMARY: &str = "reports/candidate-generation-summary.json";
const SYNONYM: &str = "reports/synonym-summary.json";
const CORPUS: &str = "reports/corpus-summary.json";
const SCORE_CAL: &str = "data/score-calibration.json";

fn load(path: &str) -> Result<serde_json::Value> {
    let text = std::fs::read_to_string(path).with_context(|| format!("reading {path}"))?;
    serde_json::from_str(&text).with_context(|| format!("parsing {path}"))
}

fn f(v: &serde_json::Value, key: &str) -> Result<f64> {
    v[key]
        .as_f64()
        .with_context(|| format!("missing numeric field '{key}'"))
}

/// `16300` → `16,300` (README house style for entry counts).
fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Every generated region, rendered from the canonical summaries.
fn regions() -> Result<Vec<(&'static str, String)>> {
    let summary = load(SUMMARY)?;
    let runs = summary["runs"]
        .as_array()
        .context("summary 'runs' missing")?;
    let base = runs.first().context("summary has no baseline run")?;
    let prod = runs.last().context("summary has no production run")?;
    let ci = |key: &str| -> Result<String> {
        let arr = prod[key].as_array().with_context(|| {
            format!(
                "missing '{key}' — regenerate the summary with `cargo run --release -- evaluate`"
            )
        })?;
        // Length-checked: a truncated or hand-edited `[lo, hi]` would panic
        // with index-out-of-bounds inside the required drift test instead of
        // saying which field to regenerate.
        anyhow::ensure!(
            arr.len() == 2,
            "'{key}' has {} elements, expected [lo, hi] — regenerate the \
             summary with `cargo run --release -- evaluate`",
            arr.len()
        );
        let lo = arr[0].as_f64().context("ci lo")?;
        let hi = arr[1].as_f64().context("ci hi")?;
        Ok(format!("{:.1}–{:.1}", 100.0 * lo, 100.0 * hi))
    };
    let row = |label: &str, b: f64, p: f64, ci: Option<String>| -> String {
        let prod_cell = match ci {
            Some(ci) => format!("**{:.2}%** (95% CI {ci})", 100.0 * p),
            None => format!("**{:.2}%**", 100.0 * p),
        };
        format!(
            "| {label} | {:.2}% | {prod_cell} | {:+.2} pp |",
            100.0 * b,
            100.0 * (p - b)
        )
    };
    let mut table = String::from(
        "\n| Metric | Baseline (prototype) | Production | Δ |\n|---|---:|---:|---:|\n",
    );
    table.push_str(&row(
        "exact top-1",
        f(base, "exact_top1")?,
        f(prod, "exact_top1")?,
        Some(ci("exact_top1_ci95")?),
    ));
    table.push('\n');
    table.push_str(&row(
        "normalized top-1",
        f(base, "normalized_top1")?,
        f(prod, "normalized_top1")?,
        Some(ci("normalized_top1_ci95")?),
    ));
    table.push('\n');
    table.push_str(&row(
        "normalized top-3",
        f(base, "normalized_top3")?,
        f(prod, "normalized_top3")?,
        None,
    ));
    table.push('\n');
    table.push_str(&row(
        "normalized top-5",
        f(base, "normalized_top5")?,
        f(prod, "normalized_top5")?,
        None,
    ));
    table.push('\n');
    let (be, pe) = (
        f(base, "mean_normalized_edit_distance")?,
        f(prod, "mean_normalized_edit_distance")?,
    );
    table.push_str(&format!(
        "| mean normalized edit distance | {be:.3} | **{pe:.3}** | {:+.3} |\n",
        pe - be
    ));

    let corpus = load(CORPUS)?;
    let corpus_headline = format!(
        "**{:.2}% exact / {:.2}% normalized** on {} entries",
        100.0 * f(&corpus, "exact_top1")?,
        100.0 * f(&corpus, "normalized_top1")?,
        thousands(corpus["n"].as_u64().context("corpus n")?),
    );

    let synonym = load(SYNONYM)?;
    let synonym_headline = format!(
        "lifts top-1 from {:.1}% normalized to **{:.2}% synonym-inclusive**; of the strict misses, ≥{}% are",
        100.0 * f(&synonym, "strict_normalized_top1")?,
        100.0 * f(&synonym, "synonym_inclusive_top1")?,
        f(&synonym["miss_breakdown"], "valid_synonym_pct")?.floor(),
    );

    // Both pipeline ECEs, from the committed calibrator itself. The
    // recalibrated one used to be hand-copied and had drifted to 0.0107; the
    // raw one sat un-generated right beside it (0.195 against a measured
    // 0.1942), so generating only half the sentence left the drift alive.
    let score_cal = load(SCORE_CAL)?;
    let pipeline_ece = format!("**{:.4}**", f(&score_cal, "validation_ece")?);
    let pipeline_ece_raw = format!("{:.4}", f(&score_cal, "raw_validation_ece")?);

    Ok(vec![
        ("results-table", table),
        ("corpus-headline", corpus_headline),
        ("synonym-headline", synonym_headline),
        ("pipeline-ece-raw", pipeline_ece_raw),
        ("pipeline-ece", pipeline_ece),
    ])
}

/// Replace every `<!-- metrics:{name} … --> BODY <!-- /metrics -->` span in
/// `text` with the freshly rendered body (the markers stay; trailing text in
/// the begin marker — a regeneration hint — is preserved).
fn replace_region(text: &str, name: &str, body: &str) -> Result<String> {
    let begin_prefix = format!("<!-- metrics:{name}");
    const END: &str = "<!-- /metrics -->";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut found = false;
    while let Some(i) = rest.find(&begin_prefix) {
        // The name must end at the marker: a space before the closing `-->`
        // (or a hint) — otherwise region `x` would also swallow `x-2`.
        if !rest[i + begin_prefix.len()..].starts_with(' ') {
            out.push_str(&rest[..i + begin_prefix.len()]);
            rest = &rest[i + begin_prefix.len()..];
            continue;
        }
        found = true;
        let marker_close = rest[i..]
            .find("-->")
            .with_context(|| format!("unclosed begin marker for region '{name}'"))?;
        let body_start = i + marker_close + "-->".len();
        let body_len = rest[body_start..]
            .find(END)
            .with_context(|| format!("region '{name}' has no `{END}` terminator"))?;
        out.push_str(&rest[..body_start]);
        out.push_str(body);
        rest = &rest[body_start + body_len..];
    }
    anyhow::ensure!(found, "README has no `<!-- metrics:{name} -->` region");
    out.push_str(rest);
    Ok(out)
}

/// Pure render: current README text in, updated README text out.
pub fn render(readme: &str) -> Result<String> {
    let mut out = readme.to_string();
    for (name, body) in regions()? {
        out = replace_region(&out, name, &body)?;
    }
    Ok(out)
}

/// `readme-metrics`: rewrite README.md's generated metric snippets in place.
pub fn run_update(readme_path: &Path) -> Result<()> {
    let readme = std::fs::read_to_string(readme_path)?;
    let updated = render(&readme)?;
    if updated == readme {
        println!("{}: metric snippets already current", readme_path.display());
    } else {
        std::fs::write(readme_path, &updated)?;
        println!("{}: metric snippets updated", readme_path.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The public-metric drift guard: the committed README must equal a fresh
    /// render from the canonical summaries. Runs under the required
    /// `cargo test --release`, so CI fails when either side moves alone.
    #[test]
    fn readme_metrics_are_current() {
        let readme = std::fs::read_to_string("README.md").expect("README.md");
        let rendered = render(&readme).expect("render from reports/*.json");
        assert!(
            rendered == readme,
            "README metric snippets disagree with reports/*.json — run \
             `cargo run --release -- readme-metrics` and commit the result"
        );
    }

    #[test]
    fn region_replacement_is_surgical() {
        let text = "a <!-- metrics:x (hint) -->OLD<!-- /metrics --> b <!-- metrics:x -->OLD2<!-- /metrics --> c";
        let out = replace_region(text, "x", "NEW").unwrap();
        assert_eq!(
            out,
            "a <!-- metrics:x (hint) -->NEW<!-- /metrics --> b <!-- metrics:x -->NEW<!-- /metrics --> c"
        );
        assert!(replace_region(text, "missing", "NEW").is_err());
        assert!(replace_region("<!-- metrics:x -->no terminator", "x", "NEW").is_err());
        // Region `x` must not swallow the prefix-sharing region `x-2`.
        let two = "<!-- metrics:x -->A<!-- /metrics --> <!-- metrics:x-2 -->B<!-- /metrics -->";
        assert_eq!(
            replace_region(two, "x", "N").unwrap(),
            "<!-- metrics:x -->N<!-- /metrics --> <!-- metrics:x-2 -->B<!-- /metrics -->"
        );
        assert_eq!(
            replace_region(two, "x-2", "M").unwrap(),
            "<!-- metrics:x -->A<!-- /metrics --> <!-- metrics:x-2 -->M<!-- /metrics -->"
        );
    }

    #[test]
    fn thousands_grouping() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(7400), "7,400");
        assert_eq!(thousands(16300), "16,300");
        assert_eq!(thousands(1234567), "1,234,567");
    }
}
