# Changelog

All notable changes to Zipper-R. The release workflow publishes the section of the tag's version as the release notes,
so keep the heading format `## [x.y.z] - yyyy-mm-dd`.

## [0.9.0] - 2026-12-20

### Fixed
- Align the package version with the release tag so release builds use consistent version metadata.
- Fix release publishing for Windows installers.

## [0.8.0] - 2026-12-19

Numbering continues from the v0.7.0 release on GitHub.

### Fixed
- 7-Zip extraction now passes selected member names as include patterns, so names such as `-rf` and `@x` are handled literally instead of parsed as switches or listfiles.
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
