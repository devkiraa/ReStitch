<p align="center">
  <img src="restitch-logo.png" width="104" height="104" alt="ReStitch logo, a sheet of paper with a torn seam">
</p>

<h1 align="center">ReStitch</h1>
<p align="center"><strong>Reconstruct torn paper from photos and scans on Windows and Linux.</strong></p>
<p align="center">
  <a href="https://github.com/devkiraa/ReStitch/releases/latest">Download ReStitch</a> ·
  <a href="#try-the-sample">Try the sample</a> ·
  <a href="#reconstruct-your-own-document">User guide</a> ·
  <a href="#build-from-source">Build from source</a>
</p>

ReStitch is an offline desktop app for piecing together torn documents. Open a photo of scattered fragments or a folder of scans. ReStitch separates the paper from the background, estimates which edges fit, and rotates the pieces into a suggested layout. You can correct the joins by hand and save the result as a **PNG**, a **multi-page PDF**, or an **editable project**.

| Before · four separate fragments | After · one reconstructed page |
| :---: | :---: |
| ![Four pieces of a field note scattered on a dark surface](sample.png) | ![The reconstructed field note with the title The coastal trail and four aligned lines of text](sample-reconstructed.png) |

The example above uses the included field note. Look at the **a** in “coastal” and the first line of the paragraph. Both cross torn edges. The result came from ReStitch using the [sample settings](#try-the-sample).

## Download and run

Choose the archive for your computer from the [latest GitHub release](https://github.com/devkiraa/ReStitch/releases/latest). Extract it before starting the app. You can use the prebuilt version without installing Rust.

| System | Archive | Start the app |
| --- | --- | --- |
| Windows x86-64 | `ReStitch-Windows-x86_64.zip` | Double-click `ReStitch.exe` in the extracted folder. |
| Linux x86-64 | `ReStitch-Linux-x86_64.tar.gz` | Open a terminal in the extracted folder and run `./ReStitch`. |

The Linux build targets Ubuntu 22.04 and compatible systems. It needs OpenGL, X11 or XWayland, and a desktop portal for file dialogs.

<details>
<summary>Verify a download with SHA-256</summary>

Download `SHA256SUMS.txt` from the same release and compare the entry for your archive with the output of the command for your system.

**Windows PowerShell**

```powershell
Get-FileHash .\ReStitch-Windows-x86_64.zip -Algorithm SHA256
```

**Linux**

```sh
sha256sum ReStitch-Linux-x86_64.tar.gz
```

</details>

## Try the sample

1. Choose **Open image** and select [sample.png](sample.png). Open just this file so the finished example stays out of the input.
2. Under **Background settings**, set **Color tolerance** to **14** and click **Detect again and reset**. You should see four pieces. The sample’s dark ink is close to the background color, so a higher tolerance can remove parts of letters along the tears.
3. Leave **Assembly** on **Auto** and click **Auto-rotate and join**. The bottom bar shows progress. Preview opens when the join finishes.
4. Choose **Fit view**. You should see one page titled *The coastal trail*. Click **Compare** to check it against the source, or open the [expected result](sample-reconstructed.png).
5. Try **Save page PNG** to export the 680 × 460 page at **1×**.

## Reconstruct your own document

### 1. Photograph or scan the pieces

- Lay the fragments flat, face up, with space between them. Keep the outer border of the photograph clear so ReStitch can estimate the background.
- Use a plain, matte surface that contrasts with both the paper and the ink. Avoid shadows across tears, reflected light and heavy patterns.
- Hold the camera directly above the page. For multiple photos, keep the camera distance and zoom fixed. Two edges photographed at different scales may appear to be different lengths.
- Use the original photos when possible. Small letters can lose their strokes in a compressed copy or a screenshot.

Use **Open image** for one photo with several pieces. Use **Open folder** for several photos or scans taken at the same scale. You can also drag a file or folder into the window. ReStitch reads JPEG, PNG, WebP, BMP and TIFF files directly inside the selected folder. Keep copies and previous exports elsewhere to avoid detecting the same piece twice.

### 2. Check the cutouts

Compare the detected count with the pieces you photographed. If a photo was taken at an angle, try **Edit → Auto perspective** or choose **Flatten** and adjust the four corners manually. Perspective correction works on a single photo and needs a flat surface. A curled or folded page may need to be photographed again.

Under **Background settings**, lower **Color tolerance** if the app removed ink or paper. Raise it gradually if parts of the background remain. Click **Detect again and reset** to check the new cutouts.

> **Save your project before starting over.** Changing perspective or detecting again rebuilds the page layout from the input. For a small correction, use the Eraser or Split tool instead.

### 3. Choose how to match pieces

| Setting | When to use it | What ReStitch does |
| --- | --- | --- |
| **Auto** | First attempt or mixed content | Chooses a matching method from the detected fragments. |
| **Print** | Newspapers, forms and printed text | Compares printed lines, color and edge shapes. |
| **Outline** | Drawings, blank margins or sparse text | Uses the shape of the torn edges. |

Click **Auto-rotate and join** to search for orientations and positions. If all fragments already face the right way, **Join without rotating** keeps their current angles. Use **Rotate page 90°** if the finished layout is sideways.

### 4. Review matches across pages

The first join separates the batch into likely pages. **Each unmatched piece gets its own page.** Later joins work on the current page. Select a thumbnail to switch pages and hover over the confidence label for more detail.

Confidence describes how strongly the visual evidence supports a match. Repeated columns or similar tears can still lead to mistakes. Zoom in and follow a line of text, a rule or the edge of a picture across each seam.

- **A piece belongs elsewhere.** In **Edit pieces**, drag it to another page thumbnail or **+ New page**. You can also use **Move to**.
- **Two pages belong together.** Use **Merge into** to put their pieces on the same page. Review the layout and join that page again if needed.
- **A join looks wrong.** Undo the join, try another matching mode, or move and rotate the pieces by hand. Unlock and ungroup pieces on the current page before rejoining.

### 5. Edit the layout

| Tool | How to use it |
| --- | --- |
| **Move** | Drag a piece or nudge it with the arrow keys. Select one piece to rotate it by 1° or 90° in either direction. |
| **Box** and **Group** | Drag a selection box or Ctrl-click several pieces. Group them to move them together. Ungroup to edit them individually. |
| **Lock** | Protect an aligned piece from accidental movement. Unlock it before rotating the whole page. |
| **Magnetic snap** | Enable it in **Edit** to align nearby matching edges. Hold Alt as you release a piece to bypass snapping. |
| **Eraser** | Brush away leftover background on a cutout. The source file stays unchanged. |
| **Split** | Draw a straight cut through a fragment when detection combined two pieces. Switch to **Move** to pull them apart. |
| **Compare** | View a reduced copy of the original photo or a grid of folder images beside the reconstruction. |

## Improve text readability

For faint print, try **Finish → Upscale → 4×**, then **Text → Read**. Read opens Preview at a minimum of 400% zoom. Drag to follow a line of text and choose **Fit view** to return to the whole page.

| Text mode | Result | Best for |
| --- | --- | --- |
| **Off** | Preserves the paper and ink colors | Checking the original appearance at 1× |
| **Clean** | Brightens the paper and strengthens faded print while retaining color in illustrations | Pages with text and photos |
| **Read** | Estimates the paper brightness around the letters and increases contrast in grayscale | Small, low-contrast print |

**Zoom** changes what you see on screen. **Upscale** changes the number of pixels in the rendered page. At 2×, a 1,000 × 1,500 page becomes 2,000 × 3,000. The physical PDF page size stays the same. Text mode and scale apply to Preview, the current PNG and **every page** in a PDF.

Use **Edit → Show possible gaps** to highlight enclosed holes in amber. This overlay appears only in Preview. **Close narrow gaps** blends nearby pixels in the output and can change fine strokes. Turn it off when you need to inspect the actual seam.

ReStitch works with the pixels in the image. It does not perform OCR, infer missing words or recover detail lost to blur. If letters merge even at 4×, try a sharper source photo or closer scans taken at the same scale.

## Save, export and recover

| Goal | Command | What you get |
| --- | --- | --- |
| Keep editing later | **Project → Save project as** | A portable `.restitch` file with cutouts, layouts, groups, locks, enhancement settings and a reduced source preview |
| Share one page | **Save page PNG** | The current page with a white or transparent background |
| Share all pages | **Save all PDF** | An image-based PDF in page order on white backgrounds. Join first and check for single-piece pages before exporting. |

Processing runs locally. Keep your source photos for future detection and for checking details. Project files and autosaves contain document images, so handle them as carefully as the originals. ReStitch can open legacy `.shreader` projects. Projects saved with Read enabled require version 1.1.1 or newer.

ReStitch checks for changes about every 10 seconds while idle. After an interruption, choose **Project → Recover autosave** before starting new work. There is one rolling snapshot. Save named projects to keep separate versions.

- **Windows** — `%LOCALAPPDATA%\ReStitch\Recovery.restitch`
- **Linux** — `$XDG_STATE_HOME/ReStitch/Recovery.restitch` or `~/.local/state/ReStitch/Recovery.restitch`

## Keyboard and mouse shortcuts

| Action | Control |
| --- | --- |
| Undo or redo a layout edit | Ctrl+Z or Ctrl+Y, up to 60 edits in the current session |
| Select multiple pieces | Ctrl-click or drag with Box |
| Nudge a selection | Arrow keys |
| Zoom | Mouse wheel or the + and − buttons |
| Pan | Right-drag or drag in Preview |
| Bypass snapping | Hold Alt while releasing a piece |
| Toggle full screen | F11 |
| Cancel a running operation when Cancel is available | Esc |

## Troubleshooting and limits

| What you see | What to try |
| --- | --- |
| One cutout contains several pieces | Use **Split** or leave wider gaps and photograph the pieces again. |
| The app finds extra pieces on a textured table | Try a plain background and even lighting. Tiny specks may be discarded during detection. |
| Several pieces remain on separate pages | Check the scale, then compare the torn edges manually. Move likely neighbors onto one page before rejoining. |
| The text is sharper but the letters still look wrong | Check **Compare**, turn off gap closing and inspect the seam at 1× with text processing off. |
| The output exceeds 40 megapixels | Lower the scale to 2× or 1×. In Edit pieces, check for a stray piece far from the rest of the page. |

A batch can contain up to **80 files** and **80 detected pieces** with a combined cropped area of **24 million pixels**. ReStitch scales large inputs together so the longest side is at most **2,500 pixels**. Automatic assembly supports **2–16 fragments per page**. A single piece can remain on its own page.

## Build from source

Install stable Rust with Cargo. Windows builds require the MSVC C++ build tools and Windows SDK resource compiler. On Ubuntu, install the native dependencies first.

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

The executable is in `target/release`. Run `cargo test --locked readme_walkthrough` to check the sample reconstruction. Optional photo regression tests use private fixtures excluded from Git. Set `RESTITCH_PHOTO`, `RESTITCH_NEW` and `RESTITCH_WEBP` to the matching six-, thirteen- and seven-piece fixtures before running `cargo test --release --locked -- --include-ignored`.

[GitHub Actions](https://github.com/devkiraa/ReStitch/actions/workflows/release.yml) tests and builds both platforms. Pushing a version tag such as `v1.1.1` publishes the archives and SHA-256 checksums after both builds pass. Pull requests and pushes to `main` run the builds without publishing.

## Report a problem

[Open an issue](https://github.com/devkiraa/ReStitch/issues/new) with your operating system, ReStitch version, matching mode, piece count and steps to reproduce the problem. Use the included sample or a non-sensitive example if you share images.
