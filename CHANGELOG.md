# Changelog

All notable changes to Zipper-R. The release workflow publishes the section of the tag's version as the release notes,
so keep the heading format `## [x.y.z] - yyyy-mm-dd`.

## [0.9.1] - 2026-12-26

A new icon and logo, and the release fixes.

### Added
- **New icon and logo:** a blue rounded square with a white zip fastener. It is the window and taskbar icon, is built into `zipper-r.exe` (Explorer, the installer and shortcuts show it), is the logo in the title bar and in Help, and is used for the Linux and macOS icons.
- `assets/` holds `logo.svg`, `icon.svg`, `icon-256.png`, `icon-512.png` and `zipper-r.ico`; `scripts/make-assets` redraws them from `src/logo.rs`. The program writes them itself with `--write-icon`, `--write-ico` and `--write-svg`.

### Fixed
- The CI lint step (`clippy`) passes: in `archive.rs` and `extraction.rs` the test modules now come last in the file.

## [0.9.0] - 2026-12-25

Polish and small hardening; no new features.

### Security
- More file types are never run from inside an archive: `url`, `chm`, `wsh`, `ws`, `psm1`, `psd1`, `ps1xml`, `msp`, `msh`, `inf`, `scf`, `application`, `gadget`, `xbap`, `library-ms`, `settingcontent-ms`, `appref-ms`.
- Office files that can contain macros (`docm`, `dotm`, `xlsm`, `xltm`, `xlam`, `pptm`, `potm`, `ppam`) still open, but first ask: "This file can contain macros – open it only if you trust the archive" with Open and Cancel.
- Windows device names are refused when extracting, also `CONIN$`, `CONOUT$`, `COM0`, `LPT0` and the superscript forms `COM¹`–`COM³` and `LPT¹`–`LPT³`.
- *Check for updates* on Windows runs Windows' own `curl.exe` by its full path (`%SystemRoot%\System32\curl.exe`); if it is missing the Help window says so and offers the releases page instead.
- Align the package version with the release tag so release builds use consistent version metadata.
- Fix release publishing for Windows installers.

### Changed
- The empty start screen lists recent archives once (on the right, with New and Open); the left side shows only Locations, and the archive tree once an archive is open.
- Undo and Redo are toolbar buttons like the others, with labels, next to Save and Save as.
- Counts use the right plural everywhere: "1 file", "1 folder", "2 folders", "1 item".
- Checksums and Verify… look like Add files and Test archive.
- README: screenshots (made with the new `--demo` option and `scripts/make-screenshots`) with made-up file names.

## [0.8.0] - 2026-12-19

Numbering continues from the v0.7.0 release on GitHub.

### Fixed
- Linux and macOS: the archive-name helper now understands Windows-style paths (`C:\x\photos.tar.gz` gives `photos`), which fixes the failing tests on those systems.
- The lint step of CI passes on Linux and macOS: no unused `mut` and no never-read fields on systems without the Windows integration.
- The version in the program, installer and release workflow matches the release tag again.

## [0.5.0] - 2026-12-19

### Added
- **Create archives:** *New* and *Add* open a dialog for ZIP, 7z, TAR.GZ, TAR.XZ and TAR.ZST (name, folder, level, method,
  solid mode, split into parts, password with AES-256, ZIP comment); folders are added recursively with empty folders kept.
- **Power features:** batch extraction ("Extract each to its own folder" with a summary), archives inside archives (read-only
  levels in the breadcrumb), checksums (CRC-32, SHA-256, MD5) with *Verify with checksum file*, optional saved passwords
  (Windows DPAPI / macOS Keychain / Linux secret service), file-name encodings for old ZIP files.
- **Previews:** colored code and text, hex view for binary files, PNG / JPEG / GIF / BMP pictures with zoom, PDFs page by
  page with Previous / Next.
- **Windows integration:** right-click menu, file associations and command-line actions (Settings > Integration); an
  installer with a Start menu shortcut and optional right-click menu / file-association tasks; the uninstaller removes the
  entries again.
- **Safety:** zip-bomb limits (with *Allow once*), smart extract (no doubled folders), Mark of the Web copied to extracted
  files on Windows, 7-Zip member names such as `-rf` or `@x` are plain names.
- **Crash reports:** an unexpected stop writes a report to the settings folder (Help > Open crash reports folder).
- **Help > About:** version, *Open-source licences* and *Check for updates* (asks GitHub; nothing is downloaded).
- **Release packaging:** THIRD-PARTY-NOTICES.txt in every download, macOS `.app` bundles, a Linux desktop entry and icon,
  optional code signing (Windows) and notarisation (macOS).

### Changed
- 7z and TAR archives are edited by streaming unchanged entries into the new file (no scratch folder); timestamps,
  permissions and attributes are kept. Edited 7z files are written without solid compression.
- Saving is crash-safe: the new file is flushed to disk and swapped in as one step.
- Opening a large archive happens in the background, with a progress window and Cancel.
- The program is now called `zipper-r` (`zipper-r.exe`).
- **RAR creation is off by default** (Settings > Advanced > *Allow creating RAR archives*); reading RAR is unchanged.
- Pre-release and forked dependencies are pinned and explained in `docs/dependencies.md`; CI runs `cargo deny`.

## [0.1.0] - 2026-12-08

First release.

- Open, preview, extract, edit and convert ZIP, RAR (all versions, read; RAR5 write), 7z, TAR (gz, bz2, xz, zst, lz4),
  single compressed files, ISO (ISO 9660, Joliet, Rock Ridge, UDF), CAB, cpio, ar / DEB, LHA / LZH and StuffIt.
- Password-protected ZIP (AES), RAR and 7z.
- Progress window with speed and estimated completion time; run in background; cancel.
- Double-click a file to open it in its default app; programs and scripts are never launched from inside an archive.
- Light and dark theme; Windows, Linux and macOS builds.
