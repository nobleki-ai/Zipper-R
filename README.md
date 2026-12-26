# Zipper-R

<p align="center"><img src="assets/logo.svg" alt="Zipper-R" width="340"></p>

A small, clean archive manager for Windows, Linux and macOS, written in Rust with
[egui](https://github.com/emilk/egui). Open, preview, extract, edit and convert
archives without needing any other program installed.

![Zipper-R with an archive open](docs/screenshots/open.png)

**Version 0.9.1** · [github.com/nobleki-ai/Zipper-R](https://github.com/nobleki-ai/Zipper-R) · MIT licence

## What's new in 0.5.0

- **Create archives:** *New* and *Add* open a dialog for ZIP, 7z, TAR.GZ, TAR.XZ and TAR.ZST (name, folder, level, method, solid mode,
  split into parts, password with AES-256, ZIP comment); folders are added recursively with empty folders kept.
- **Faster edits:** 7z and TAR archives are edited by streaming unchanged entries into the new file (no scratch folder);
  timestamps, permissions and attributes are kept. Saving is crash-safe (flushed, then swapped in one step).
- **Safety:** zip-bomb limits, no doubled folders ("smart extract"), 7-Zip names that look like switches are harmless,
  Mark of the Web is copied to extracted files on Windows.
- **Power features:** batch extraction, archives inside archives, checksums (CRC-32, SHA-256, MD5) and checksum-file
  verification, optional saved passwords (Windows DPAPI / macOS Keychain / Linux secret service), file-name encodings for old ZIPs,
  previews for PDF (first page), hex and highlighted code.
- **Windows integration:** right-click menu, file associations and command-line actions (Settings > Integration); an installer
  with a Start menu shortcut whose uninstaller removes those entries.
- **RAR creation is off by default** (Settings > Advanced > *Allow creating RAR archives*); reading RAR is unchanged.
- **Help > About** shows the version and *Check for updates* (asks GitHub for the latest release; nothing is downloaded).

## Screenshots

| | |
| --- | --- |
| ![The start screen with recent archives](docs/screenshots/empty.png)<br>Start screen: recent archives on the right, New and Open | ![An open archive](docs/screenshots/open.png)<br>An open archive with its details on the right |
| ![The Extract window](docs/screenshots/extract.png)<br>Extract window: destination, conflicts, smart extract | ![Dark mode](docs/screenshots/dark.png)<br>Dark mode |

The pictures show made-up file names. To retake them after a change: `cargo build --release`, then
`powershell -File scripts/make-screenshots.ps1` (Windows) or `sh scripts/make-screenshots.sh` (Linux, macOS). They use
`--screenshot <file>` with `--demo`, `--demo=empty`, `--demo=extract` and `--dark` (see `src/demo.rs`).

## Features

- **Open & extract:** ZIP (and zip-based files such as docx, xlsx, epub, apk, jar), RAR (all versions, via the
  free [`rars`](https://crates.io/crates/rars) crate), 7z, TAR, TAR.GZ, TAR.BZ2, TAR.XZ, TAR.ZST, TAR.LZ4 and single
  GZ / BZ2 / XZ / ZST / LZ4 files. Also built in (read-only, pure Rust): **ISO** discs (ISO 9660 with Joliet and
  Rock Ridge, plus UDF via the free `hadris-udf` library), **CAB**, **cpio**, **ar / DEB**, **LHA / LZH** and **StuffIt**. Any of them can be converted with
  *Save as…*. Rarer formats (WIM, DMG, VHD, …) work when [7-Zip](https://www.7-zip.org/) is installed.
- **Password-protected archives:** ZIP (AES), RAR and 7z. Entering a password keeps the archive ready to extract or
  preview; it never starts an automatic integrity test. You can leave the password unset until extraction or preview.
  Archives with encrypted file names need a password to show their contents. **Test** runs only when you choose it.
- **Edit:** add files, delete, rename, create folders, encrypt (ZIP and RAR). Works on ZIP, RAR, 7z and the TAR family.
  Changes are made on a private copy — use **Save**, **Undo** and **Redo**, and you get a warning before closing with
  unsaved changes. 7z and TAR edits stream unchanged entries into the new archive, so nothing is unpacked to a temporary folder.
- **Save as…** converts an archive to ZIP, 7z, RAR, TAR, TAR.GZ, TAR.BZ2, TAR.XZ, TAR.ZST or TAR.LZ4.
- **Double-click a file** to extract just that file to a temporary folder and open it in your default app.
  On Windows, files open through their registered file association, not File Explorer; a missing default app is reported.
  **Preview** shows text (colored for common code types), a hex view for binary files, PNG, JPEG, GIF (first frame) and BMP pictures with zoom, and PDFs page by page (Previous / Next)
  inside the app. Other picture formats (WebP, TIFF, …) open in your default app; programs and scripts are never launched from inside an archive.
- **Targeted RAR reads:** small single files are read directly, without decompressing unrelated files or writing preview
  files to disk. Larger selections skip independent unselected files and stop after the last selected member. Solid
  archives may still need to decode preceding files to rebuild compression history.
- **Progress:** overall and current-file bars show measured bytes, file counts, speed, elapsed time and an estimated
  completion time (UTC). Estimates appear once enough data is available. Conversions show progress for each phase.
  **Run in background** hides the progress window while work continues; **Show progress** in the status bar brings it
  back. **Cancel** cooperatively stops the operation; codec setup or a solid-history step may take a moment to stop.
  User-requested extraction stages files in the destination before publishing them: cancellation or decode failure
  removes incomplete temporary files instead of leaving partial final files. If cancelled while publishing, completed
  files/replacements are kept; this is not a full rollback. Cleanup errors are reported. Cancelled edits and conversions do not
  replace the original archive. Steps without detailed callbacks show a waiting state rather than invented percentages.
- **UDF disc images:** browse the real UDF contents of Windows/DVD images, including hybrid ISO/UDF discs whose
  ISO9660 view only contains a compatibility readme. Preview and extract selected files without mounting the disc.
- **Archive names:** the lower navigation and status displays are retained; duplicate top filename displays are removed.
  Breadcrumbs scroll horizontally.
- **Help** includes the supported-format table, editing restrictions, and common shortcuts.
- **Safer extraction:** choose **Skip existing files** (default), **Replace existing files**, or **Rename extracted files**
  (numbered names preserve both copies). The selected files are decoded once into a temporary staging folder on the
  destination drive before publication; final-file replacement is atomic per file, not transactional for the whole job.
  Reported file sizes are checked against available space first, including selected files that may later be skipped.
  Formats with unknown sizes cannot be fully preflighted; disk-full errors are reported and staged files cleaned up.
  Links/reparse points beneath the chosen destination root and unsafe paths are rejected; an archive cannot overwrite itself.
  Staging temporarily needs room for the entire selected output in addition to existing files. Empty created folders
  may remain after cancellation. Normal completion, errors and cancellation clean staging; a crash or forced termination
  can leave a `.zipper-extract-` folder that may be removed when no operation is running.
- **Extraction shortcuts:** choose from the last eight successful destinations, optionally open the folder on completion,
  or use **Open destination** after extraction. Recent folders are saved locally; save/load failures are reported.
- **Open** beside **Add** opens an archive without using the menu. The unfinished Share button is hidden.
- **Split RAR sets** (`.part1.rar`, `.rar` + `.r00`, `name.part1_Something.rar` …): open any part and the other parts
  in the same folder are found automatically. A damaged file inside a set is reported and recovered as far as possible,
  and the other files are still extracted.
- **Split** big archives into numbered parts.
- Drag files **in** to add them, drag files **out** to extract them, sort by any column, search, recent files.
- **Light and dark mode** (toggle in the title bar).

Keyboard: `Ctrl+S` save · `Ctrl+Shift+S` save as · `Ctrl+Z` / `Ctrl+Y` undo / redo · `F2` rename · `Del` delete.

## Format support

Read means browse and extract. Edit means add, delete, rename and create folders.

| Format | Read | Edit | Notes |
| --- | :---: | :---: | --- |
| ZIP and ZIP-based files | ✓ | ✓ | Includes DOCX, XLSX, EPUB, APK and JAR; archive editing, not document editing. |
| RAR | ✓ | ✓ | Reads all versions; writes RAR5. Multipart RAR is read-only. |
| 7z | ✓ | ✓ | Some unsupported methods require installed 7-Zip. |
| TAR, TAR.GZ, TAR.BZ2, TAR.XZ, TAR.ZST, TAR.LZ4 | ✓ | ✓ | Can also be created with Save as. |
| GZ, BZ2, XZ, ZST, LZ4 | ✓ | — | Single compressed files. |
| ISO (ISO9660, Joliet, Rock Ridge, UDF) | ✓ | — | No mounting required. |
| CAB, CPIO, AR / DEB | ✓ | — | Built in. |
| LHA / LZH, StuffIt | ✓ | — | Built in. |
| WIM, DMG, VHD and others | ✓* | — | *Requires installed 7-Zip and a format it supports. |

Encryption creation is supported for ZIP and RAR only. Editing ZIP-based documents can invalidate their
application-specific structure or signatures. The same table is available from **Help** in the app.

## Size and build checks

Measured on 0.9.1 (Windows, `cargo build --release`): the release executable is
**12,740,608 bytes (12.74 MB / 12.15 MiB)**. The development executable is 72,394,752 bytes (72.39 MB); it is not the
download, and neither are the build cache or debug symbols. The Windows installer is a little smaller than the program plus
its documents, because Inno Setup compresses it (LZMA2).

| Release executable section | Bytes | Share |
| --- | ---: | ---: |
| Executable code (`.text`) | 8,436,224 | 69.8% |
| Read-only data (`.rdata`) | 3,393,024 | 28.1% |
| Unwind metadata (`.pdata`) | 182,272 | 1.5% |
| Relocations (`.reloc`) | 69,120 | 0.6% |
| Writable data (`.data`) | 5,120 | <0.1% |

How the size changed:

| Version / step | Release executable |
| --- | ---: |
| 0.1.0 (first release build) | 9.29 MB |
| After size tuning (`opt-level = "z"`, PNG-only image support, no in-app JPEG/GIF/BMP preview) | 8.39 MB |
| 0.5.0 before the power features | 8.44 MB |
| 0.5.0 with PDF preview, checksums, name encodings, saved passwords, batch and nested archives | 12.05 MB |
| 0.5.0 with streaming edits, About / update check, shell integration | 12.09 MB |
| 0.5.0 final (JPEG, GIF and BMP preview, PDF page navigation) |  12.24 MB |
| 0.5.0 release candidate (licence notices built into the program, crash reports, `zipper-r` name) |  12.64 MB |
| 0.9.0 (polish and hardening) |  12.69 MB |
| 0.9.1 (new icon and logo built into the program) | **12.74 MB** |

The last 0.4 MB is the licence list (THIRD-PARTY-NOTICES.txt, 390 KB of text) that is built into the program so Help > Open-source licences always works. Most of the 3.6 MB growth in 0.5.0 before that comes from the PDF renderer (`hayro`, which embeds the standard PDF fonts, hence the
larger read-only data); the hashing, encoding-detection and DPAPI code is small by comparison. The individual
linked sizes were **not** measured crate by crate, because link-time optimization makes per-library file sizes misleading.
The release profile uses size optimization, whole-program LTO, one codegen unit, abort-on-panic and symbol stripping.
If the PDF preview is not worth about 3.5 MB to you, removing the `hayro` dependency and `preview::pdf_first_page` is the
single biggest saving available; the rest of the app does not depend on it.

For routine updates, use `cargo build` only. Full tests, optimized release builds, screenshots and visual comparisons
are for release preparation: run `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` and
`cargo deny check`, build with `--release`, and re-measure the numbers above.

## Download

Get the build for your system from the [Releases](../../releases) page. Every download contains
`THIRD-PARTY-NOTICES.txt` (the licences of the open-source packages Zipper-R is built from); in the app it opens from
**Help > Open-source licences**. Checksums are in `SHA256SUMS.txt`. Release notes are the matching section of
[CHANGELOG.md](CHANGELOG.md).

| System | File |
| --- | --- |
| Windows (64-bit) | `zipper-r-<tag>-windows-x86_64-setup.exe` (installer) or `zipper-r-<tag>-windows-x86_64.zip` |
| Linux (x86-64 / ARM64) | `zipper-r-<tag>-linux-x86_64.tar.gz` / `zipper-r-<tag>-linux-aarch64.tar.gz` |
| macOS (Apple Silicon / Intel) | `zipper-r-<tag>-macos-aarch64.zip` / `zipper-r-<tag>-macos-x86_64.zip` (contains `Zipper-R.app`) |

**Windows.** Unzip and run `zipper-r.exe`, or use the installer: Start menu shortcut, optional desktop icon, and two
unchecked options — *Add Zipper-R to the right-click menu* and *Open archives with Zipper-R* — that only change your own
Windows account (no administrator rights). Uninstalling removes those entries again. Windows builds are code-signed only
when the maintainers have added a signing certificate to the release workflow; an unsigned build makes SmartScreen ask you to
confirm.

**macOS.** The `.app` is signed and notarised only when the maintainers have added Apple signing secrets to the release
workflow. Until then the macOS downloads are marked **preview (unsigned)** (`...-unsigned-preview.zip`). To open an unsigned
app: unzip it, move `Zipper-R.app` to Applications, right-click it, choose **Open**, and choose **Open** again in the dialog.
If macOS still refuses, run `xattr -dr com.apple.quarantine /Applications/Zipper-R.app` in Terminal.

**Linux.** Unpack the `.tar.gz` and run `./zipper-r`. It also holds `zipper-r.desktop` and `zipper-r.png`; `INSTALL.txt`
shows how to add them to your applications menu. You need GTK 3 (it is on almost every desktop).

**If the program stops unexpectedly** it writes a short report (version, system, message, place in the code; no archive names
or passwords) to the `crash` folder of the settings folder and, on Windows, tells you where. Open it with **Help > Open crash
reports folder** and attach the file when you report the problem.

## Build from source

The program is built as `zipper-r` (`zipper-r.exe` on Windows): `target/release/zipper-r`.

You need [Rust](https://rustup.rs) (stable) and a C compiler. On Linux also install:

```sh
sudo apt-get install pkg-config libgtk-3-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
  libx11-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libssl-dev libxdo-dev
```

```sh
cargo run --release                   # start the app
cargo run --release -- some.zip       # open a file straight away
cargo run --release -- --screenshot out.png   # save a picture of the window and exit
```

## Publishing a release (maintainers)

1. Bump `version` in `Cargo.toml`, update `Cargo.lock`, move the changes into a new `## [x.y.z] - date` section of `CHANGELOG.md` (it becomes the
   release notes), update the README, and run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`
   and `cargo deny check`. Run `cargo about generate about.hbs > THIRD-PARTY-NOTICES.txt` to refresh the licence list that is
   built into the program (Help > Open-source licences) and commit it.
2. **Test first:** `git tag v0.9.1-rc1 && git push origin v0.9.1-rc1`. A tag with a suffix is published as a *pre-release*.
   Check that every file in it opens, runs and contains `THIRD-PARTY-NOTICES.txt` (the workflow's last step also checks this).
3. Release: `git tag v0.9.1 && git push origin v0.9.1` (the tag must match the version in `Cargo.toml`, apart from the suffix).
4. The **Release** workflow tests and builds Windows, Linux and macOS packages, the Windows installer and the macOS `.app`,
   and attaches everything to the GitHub Release. Optional signing switches on when these repository secrets exist:
   `WINDOWS_CERT_BASE64` + `WINDOWS_CERT_PASSWORD` (Windows) and `APPLE_CERT_BASE64`, `APPLE_CERT_PASSWORD`, `APPLE_ID`,
   `APPLE_TEAM_ID`, `APPLE_APP_PASSWORD` (macOS sign + notarise). Without them the macOS files are labelled
   *preview (unsigned)* in their name and in the release notes.
5. CI (`.github/workflows/ci.yml`) runs `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test` on all three systems,
   `cargo deny check` (licences and security advisories) and checks that the licence notices can be generated.
   Pre-release dependencies are pinned and explained in `docs/dependencies.md`.

## Notes & limits

- Editing rebuilds the archive: edited RAR files are written in the RAR5 format; very large archives take a moment.
- Encrypting an existing archive works for ZIP and RAR; new 7z and ZIP archives can be created with a password in the Create dialog. Dropping folders is supported.
- Edited 7z archives are written without solid compression (each file is compressed on its own), so they can be somewhat larger than the original.
- The last measured Windows release executable is 12.74 MB (0.9.1); see the size analysis above. Size is kept down by using the OpenGL renderer, a trimmed set of compression options and a size-optimised release build.
- Free software under the MIT license — see [LICENSE](LICENSE). Built on the work of the egui, rars, zip,
  sevenz-rust2, tar, flate2, bzip2, liblzma, zstd and lz4_flex crates.



