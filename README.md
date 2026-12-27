# ReStitch — Torn Paper Reconstruction for Windows and Linux

[Download the latest release](https://github.com/devkiraa/ReStitch/releases/latest) · [Build status](https://github.com/devkiraa/ReStitch/actions/workflows/release.yml) · [Report a problem](https://github.com/devkiraa/ReStitch/issues)

ReStitch is an offline Rust desktop app for reassembling torn documents from photos and scans. It separates paper fragments from the background, estimates their rotation, and compares torn edges, printed lines and colors. You can correct the layout by hand and export a PNG or multi-page PDF. Your documents stay on your computer.

## Download and run

| System | Release file | Start |
| --- | --- | --- |
| Windows x86-64 | `ReStitch-Windows-x86_64.zip` | Extract the ZIP and run `ReStitch.exe`. |
| Linux x86-64 | `ReStitch-Linux-x86_64.tar.gz` | Extract the archive and run `./ReStitch` in a graphical session. |

The Linux build targets Ubuntu 22.04 or compatible systems with OpenGL, X11 or XWayland, and a desktop portal for file dialogs. Each release includes SHA-256 checksums. On Linux, use `sha256sum ReStitch-Linux-x86_64.tar.gz`. On Windows, use `Get-FileHash .\ReStitch-Windows-x86_64.zip` in PowerShell and compare the hash with the release's `SHA256SUMS.txt`.

## How to reconstruct a torn document

1. Place fragments face up on a contrasting surface. Leave space between pieces and a clear border around the photo. Shoot from directly above in even light.
2. Choose **Open image** or **Open folder**. You can also drag files or a folder into the window. Supported formats include JPEG, PNG, WebP, BMP and TIFF. Keep photos at the same scale.
3. Check the cutouts. For a tilted photo, try **Edit → Auto perspective** or **Flatten** to adjust four corners. To remove remaining background, adjust **Background settings → Color tolerance** and detect again. These operations reset the layout.
4. Choose **Auto-rotate and join**. Use **Print** for printed pages, **Outline** for shape matching, or **Join without rotating** to keep the current angles.
5. Inspect the seams in **Preview**. Switch to **Edit pieces** to correct a match. Use **Save page PNG** for one page or **Save all PDF** for every page in order.

Try the [sample image](sample.png) with Auto mode to explore the tools without using a personal document.

![Four separated fragments of a torn field notes page on a dark background](sample.png)

## Editing and page management

- **Move** a piece by dragging or nudging with arrow keys. Ctrl-click or use **Box** to select several pieces. Group them to move them together. Ungroup before individual edits or rejoining.
- **Lock** prevents accidental moves. **Edit → Magnetic snap** aligns nearby matching edges. Hold Alt when releasing to bypass snapping.
- **Eraser** removes pixels from a cutout. **Split** cuts it along a straight line. Neither changes the source file.
- **Ctrl+Z** and **Ctrl+Y** undo and redo up to 60 layout edits in the current session. **F11** toggles full screen. Scroll to zoom, right-drag to pan, or drag in Preview.
- **Compare** shows a reduced copy of the original photo or a grid of folder images alongside the reconstructed page.
- The first join groups pieces into pages. Unmatched pieces get separate pages. Switch pages using thumbnails. Drag a piece to another tab or **+ New page**, or use **Move to** and **Merge into**. Later joins affect the current page.
- **Edit → Show possible gaps** highlights enclosed holes in amber for review. **Close narrow gaps** blends nearby pixels and may change letters or fine details. Keep the originals for verification.

## Projects, privacy and recovery

Choose **Project → Save project as** to save a portable `.restitch` file with cutouts, page layouts, groups, locks and a reduced source preview. Treat projects and recovery files as sensitive if the original document is private. Older `.shreader` projects can still be opened.

ReStitch checks for changes about every 10 seconds when idle. Choose **Project → Recover autosave** before opening other work. There is one rolling snapshot. Save named projects to keep separate copies.

- Windows stores it in `%LOCALAPPDATA%\ReStitch\Recovery.restitch`.
- Linux uses `$XDG_STATE_HOME/ReStitch/Recovery.restitch` or `~/.local/state/ReStitch/Recovery.restitch`.

## Limits

Automatic assembly supports up to 16 fragments per page and up to 80 files or pieces per batch, with a 24-million-pixel cropped area limit. Input dimensions are scaled to at most 2,500 pixels per side. Tiny specks may be discarded. Similar text, shadows, warped paper and missing edges can lead to false joins or missed matches. ReStitch compares visual patterns. It does not transcribe text, recover missing words or create searchable PDFs.

## Build from source

Install stable Rust with Cargo and clone this repository. Windows builds require the MSVC C++ build tools and Windows SDK resource compiler. On Ubuntu, install the native dependencies first.

```sh
sudo apt-get update
sudo apt-get install build-essential pkg-config libx11-dev libxkbcommon-dev libxcb-shape0-dev libxcb-xfixes0-dev libgl1-mesa-dev libwayland-dev
```

```sh
git clone https://github.com/devkiraa/ReStitch.git
cd ReStitch
cargo test --locked
cargo build --release --locked
```

The executable is in `target/release`. Optional photo regression tests use private fixtures excluded from Git. Set `RESTITCH_PHOTO`, `RESTITCH_NEW` and `RESTITCH_WEBP` to the matching six-, thirteen- and seven-piece fixtures before running `cargo test --release --locked -- --include-ignored`.

## Releases

[GitHub Actions](.github/workflows/release.yml) tests and builds on Windows and Linux. Pushing a version tag such as `v1.0.0` publishes both archives and checksums after both builds pass. Pull requests and main branch pushes build without publishing.

