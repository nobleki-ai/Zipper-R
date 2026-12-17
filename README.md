# Zipper-R

A small, clean archive manager for Windows, Linux and macOS, written in Rust with
[egui](https://github.com/emilk/egui). Open, preview, extract, edit and convert
archives without needing any other program installed.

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
  unsaved changes.
- **Save as…** converts an archive to ZIP, 7z, RAR, TAR, TAR.GZ, TAR.BZ2, TAR.XZ, TAR.ZST or TAR.LZ4.
- **Double-click a file** to extract just that file to a temporary folder and open it in your default app.
  On Windows, files open through their registered file association, not File Explorer; a missing default app is reported.
  **Preview** still shows text and images (png, jpg, gif, bmp) inside the app. Other preview types open in your default
  app; programs and scripts are never launched from inside an archive.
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

The existing Windows release executable, measured before this Help update, is **9,291,264 bytes (9.29 MB / 8.86 MiB)**,
already below the 10 MB target. The development executable is **56,090,624 bytes (56.09 MB)**; it is not the release download.
The build cache, intermediate libraries and debug symbols are development artifacts, not files to distribute.

| Release executable section | Bytes | Share |
| --- | ---: | ---: |
| Executable code (`.text`) | 7,268,352 | 78.2% |
| Read-only data (`.rdata`) | 1,871,360 | 20.1% |
| Unwind metadata (`.pdata`) | 120,832 | 1.3% |
| Relocations (`.reloc`) | 25,088 | 0.3% |
| Writable data (`.data`) | 4,608 | <0.1% |

The remainder is executable headers/alignment. GUI/rendering, archive codecs, filesystem readers, image decoders
and embedded fonts contribute code/data; their individual linked sizes have **not** been measured. Intermediate-library
file sizes would not reliably identify their contribution after link-time optimization.
The release profile already uses size optimization, whole-program LTO, one codegen unit, abort-on-panic and symbol stripping.
No format or preview support was removed to shrink the app. Further size tuning should be measured during release,
including whether `opt-level = "z"` beats the current `"s"`; a smaller result is not guaranteed.

For routine updates, use `cargo build` only. Full tests, optimized release builds, screenshots and visual comparisons
are reserved for release preparation unless specifically requested. The new release size must be remeasured then, including the extraction safeguards and their small filesystem/tempfile dependencies.

## Download

Get the build for your system from the [Releases](../../releases) page:

| System | File |
| --- | --- |
| Windows (64-bit) | `zipper-r-<version>-windows-x86_64.zip` |
| Linux (x86-64 / ARM64) | `zipper-r-<version>-linux-x86_64.tar.gz` / `zipper-r-<version>-linux-aarch64.tar.gz` |
| macOS (Apple Silicon / Intel) | `zipper-r-<version>-macos-aarch64.tar.gz` / `zipper-r-<version>-macos-x86_64.tar.gz` |

Unzip it and run `zipper-r` (`zipper-r.exe` on Windows). Checksums are in `SHA256SUMS.txt`.

> The builds are not code-signed. Windows SmartScreen may ask you to confirm, and on macOS you may need to
> right-click → **Open** the first time (or run `xattr -d com.apple.quarantine zipper-r`).
> On Linux you need GTK 3 installed (it is on almost every desktop).

## Build from source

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

1. Change `repository` in `Cargo.toml` to your GitHub address and bump `version`.
2. Commit, then tag and push: `git tag v0.1.0 && git push origin v0.1.0`.
3. The **Release** workflow builds Windows, Linux and macOS packages and attaches them to a new GitHub Release.

## Notes & limits

- Editing rebuilds the archive: edited RAR files are written in the RAR5 format; very large archives take a moment.
- Encrypting works for ZIP and RAR only. Adding whole folders by drag-and-drop is not supported yet (files only).
- The last measured Windows release executable is 9.29 MB; see the size analysis above. Size is kept small by using the OpenGL renderer, a trimmed set of compression options and a size-optimised release build.
- Free software under the MIT license — see [LICENSE](LICENSE). Built on the work of the egui, rars, zip,
  sevenz-rust2, tar, flate2, bzip2, liblzma, zstd and lz4_flex crates.



