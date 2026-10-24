# GLib 0.18.5: upstream string-iterator soundness backport

Upstream package: https://crates.io/crates/glib/0.18.5

Official registry archive: https://crates.io/api/v1/crates/glib/0.18.5/download

Archive SHA-256: `233daaf6e83ae6a12a52055f568f9d7cf4671dabb78ff9560ab6da230ce00ee5`.

The published source, original Cargo manifests, COPYRIGHT and MIT LICENSE are retained. The package version remains **0.18.5**. The workspace uses `[patch.crates-io]` to select this directory; it does not claim that this is the upstream 0.20 release.

## Exact patch

- Advisory: https://rustsec.org/advisories/RUSTSEC-2024-0429.html
- Official upstream fix: https://github.com/gtk-rs/gtk-rs-core/pull/1343
- Commit: `b5a4071e439bef2b5eea76c3aa25e5ae84839e34`.
- Only two existing source lines change, in `src/variant_iter.rs`, `VariantStrIter::impl_get`: the null pointer is declared `let mut p`, and `g_variant_get_child` receives `&mut p` instead of `&p`. This corrects the C variadic out-argument's mutability without changing public APIs.
- Original downloaded patch and applied diff: `../../evidence/rust-dependency-audit/upstream-patches/`.

## Verification and residual advisory

The official patch dry-run applied cleanly to the registry 0.18.5 source. Optimized upstream iterator tests and their actual outcome are recorded in `../../evidence/rust-dependency-audit/glib-release-regression.log` and `../../docs/DEPENDENCY_AUDIT.md`. Test targets and logs are outside this vendored source directory.

The original registry scan reports RUSTSEC-2024-0429 for 0.18.5. The measured post-backport cargo-audit 0.22.2 run omits this path dependency, so disappearance of that finding is **not** evidence of a fix. Retain the original raw result and assess this backport using the exact diff and optimized regression evidence. Do not ignore the advisory or falsify the package version to obtain a green report. The separate `proc-macro-error` maintenance warning is not addressed by this patch.
