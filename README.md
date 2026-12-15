# Zipper-R

A small, clean archive manager for Windows, Linux and macOS, written in Rust with
[egui](https://github.com/emilk/egui). Open, preview, extract, edit and convert
archives without needing any other program installed.

## Features

- **Open & extract:** ZIP (and zip-based files such as docx, xlsx, epub, apk, jar), RAR (all versions, via the
  free [`rars`](https://crates.io/crates/rars) crate), 7z, TAR, TAR.GZ, TAR.BZ2, TAR.XZ, TAR.ZST, TAR.LZ4 and single
  GZ / BZ2 / XZ / ZST / LZ4 files. Optional extras (ISO, CAB, ARJ, WIM, DEB, RPM, …) work when
  [7-Zip](https://www.7-zip.org/) is installed.
- **Password-protected archives:** ZIP (AES), RAR and 7z — Zipper-R asks for the password when needed.
- **Edit:** add files, delete, rename, create folders, encrypt (ZIP and RAR). Works on ZIP, RAR, 7z and the TAR family.
  Changes are made on a private copy — use **Save**, **Undo** and **Redo**, and you get a warning before closing with
  unsaved changes.
- **Save as…** converts an archive to ZIP, 7z, RAR, TAR, TAR.GZ, TAR.BZ2, TAR.XZ, TAR.ZST or TAR.LZ4.
- **Preview** text and images (png, jpg, gif, bmp) without extracting.
- **Split** big archives into numbered parts.
- Drag files **in** to add them, drag files **out** to extract them, sort by any column, search, recent files.
- **Light and dark mode** (toggle in the title bar).

Keyboard: `Ctrl+S` save · `Ctrl+Shift+S` save as · `Ctrl+Z` / `Ctrl+Y` undo / redo · `F2` rename · `Del` delete.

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
- The Windows download is about 8 MB. Size is kept small by using the OpenGL renderer, a trimmed set of compression options and a size-optimised release build.
- Free software under the MIT license — see [LICENSE](LICENSE). Built on the work of the egui, rars, zip,
  sevenz-rust2, tar, flate2, bzip2, liblzma, zstd and lz4_flex crates.

