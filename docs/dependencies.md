# Pre-release and forked dependencies

Zipper-R pins these crates to one **exact** version (`=`), so a build never silently picks up a
different pre-release. `cargo deny` (see `deny.toml`, run in CI) checks licences and security
advisories for the whole tree, including these.

| Crate | Version | Why it is used | Risk | Exit plan |
|---|---|---|---|---|
| `atlas-archive`, `atlas-fs-core` | `=26.1.1-a` | Reads CAB, LHA/LZH, StuffIt, cpio and ar in one safe-Rust crate with size limits built in. | Date-versioned pre-release, small user base. Read-only use, bounded by `Limits`. | Per format: `cab`, `ar` and `cpio` exist as stable crates; LHA and StuffIt have no maintained alternative, so those two would be dropped or delegated to 7-Zip. |
| `newtua-cdfs` | `=0.2.4-newtua.1` | A maintained fork of `cdfs` (ISO 9660) with Joliet and Rock Ridge fixes the original lacks. | Fork; upstream `cdfs` is unmaintained. Read-only. | Switch back to `cdfs` if the fixes are merged upstream, or to `hadris-fs` which already reads ISO 9660 in this tree. |
| `hadris-udf`, `hadris-fs`, `hadris-storage` | `=3.0.0-rc.4` | The only pure-Rust UDF reader (Windows install ISOs, Blu-ray). | Release candidate; API may change before 3.0. Read-only, tests build real UDF images. | Move to `3.0.0` when released (the tests will show any change); otherwise fall back to 7-Zip for UDF. |

Rules when changing any of them:

1. Update the exact version in `Cargo.toml` and run `cargo test` (UDF, ISO, CAB, LHA tests build their own images).
2. Run `cargo deny check` and note any new advisory here.
3. Re-measure the release size (README, "Size").
