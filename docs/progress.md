# Development progress

## 2026-12-15 · 0.8.0: Clinical

Version bumped to 0.8.0 (workspace crates only in `Cargo.lock`), with the changelog's Unreleased section as 0.8.0: the rename to Clinical with the orb icon, ⌘Q and Alt+F4 quitting, narrow-window fixes, the curved details-card entrance, the flat back-to-top button and the toast's inset countdown line. Download names stay `Storage-Clinic-<v>-…`, so 0.7.0 copies can update to it.

## 2026-12-15 · Calmer card entrance, flat back-to-top button

The tarot-style flip of Space's details card felt too playful, so it is gone (`tarot`, `tarot_reveal`, `card_back`). The card now glides in on a curve (`ui::curve_in`, 700 ms, cubic ease-out): it sets off 56 px to the right and 56 px down (45°), fading in with a smoothstep over the whole glide so it only turns solid as it lands, and the drop settles faster than the slide (`ui::curve` squares the remaining distance for the drop), so the path bends and the card arrives level from the right. Tested by `card_curves_in_from_the_bottom_right_and_settles_level`. The files table's back-to-top button lost its shadow, which the table clipped at its edge. The toast's countdown line now spans only the straight part of its bottom edge (inset by `SOFT_RADIUS` on both sides), because GPUI clips to the card's rectangle, not its rounded corners, and a full-width line poked past the curves. Checks on macOS 27.2: rustfmt, strict Clippy with `ui-smoke`, the new unit test and the full UI smoke run. The motion was checked in the running app only.

## 2026-12-15 · Renamed to Clinical, orb icon

The app is now called Clinical everywhere a person sees it: the terms, error messages, the CSV export name (`clinical-scan-<id>.csv`), the macOS bundle's `CFBundleName` and `CFBundleDisplayName` (Dock and menu bar), the DMG volume, the GitHub release title, and the Windows installer's AppName, publisher, Start menu and desktop shortcuts (old `Storage Clinic.lnk` shortcuts are removed by `[InstallDelete]`), plus the README and doc titles. Kept on purpose:
- The data folder `Storage Clinic` and `STORAGE_CLINIC_*` variables, so existing scans, history and journals stay put.
- The download names `Storage-Clinic-<v>-…`, the bundle folder `Storage Clinic.app`, the checksum list's first line `Storage Clinic <v>`, the bundle identifier `com.storageclinic.desktop`, the Windows AppId and install folder. Installed copies' updaters and upgrades look for exactly these; renaming them needs a release whose updater accepts both names first.
- The crate and binary `storage-clinic`.

The terms are versioned (`TERMS_VERSION` stays 1), so the wording change does not ask anyone to accept again. New app icon: concept C, a blended rainbow orb with a white hourglass on warm paper (`assets/icon/icon.svg`, rendered to `AppIcon.icns` and `icon.ico` as before). `test_package.py` checks `CFBundleName` is Clinical.

Checks on macOS 27.2: rustfmt, the workspace tests, strict Clippy, Windows-target Clippy and the package tests. The UI smoke run passed in a copy of the tree with the committed `ui_smoke/showcase.rs`, because another session's uncommitted edit to that file does not compile yet. Not checked: the renamed Windows installer, and the Dock name on a packaged build.

## 2026-12-15 · Quit shortcuts

⌘Q did nothing on macOS: the app had no Quit action and no app menu. `main.rs` now declares `app::Quit`, binds it to `cmd-q` on macOS and `alt-f4` elsewhere, handles it with `cx.quit()`, and sets a macOS app menu, Clinical → Quit Clinical, which shows the shortcut. On Windows, Alt+F4 already closed the window and quit through `on_window_closed`; the binding makes sure it still quits if the app gets the key first. Checks on macOS 27.2: rustfmt, strict Clippy with `ui-smoke`, and Windows-target Clippy. Not checked by hand: ⌘Q in the running app and Alt+F4 on Windows.

## 2026-12-15 · Narrow-window fixes after 0.7.0

At half-screen width, Clean up's badge spilled past the tab pill, and the 48 px between columns squeezed the copy rows until Keep was pushed out of the card. Fixes:
- The badge shows `compact_count` (999, then 1.2k, 35k, 1.2M; tested by `big_counts_stay_short`), and `tab_width` allows 0.62 em per character plus 4 px, because Monaspace advances a little over 0.6 em.
- `soft_shadow`'s lift is tighter (8 px down, 20 px blur, -6 px spread), so `SHADOW_ROOM` drops to 16 px and columns sit 32 px apart.
- A copy row wraps: the path keeps at least 120 px, and the evidence, Claude note, risk chip and Keep move together onto a second, right-aligned line when they do not fit.

Checks on macOS 27.2: rustfmt, strict Clippy with `ui-smoke`, 57 unit tests and the full UI smoke run. The smoke window is 1,280 px, so the half-screen layout was checked in the running app only.

## 2026-12-15 · 0.7.0: warm Dia-style redesign, motion, new icon

Version bumped to 0.7.0 (workspace crates only in `Cargo.lock`), with the changelog's Unreleased section as 0.7.0. New app icon: `assets/icon/icon.svg` is the brand hourglass (`assets/brand/clinical.svg`, scaled 26×) with a soft lift shadow on a warm paper squircle. `AppIcon.icns` was rendered with `rsvg-convert` (16–1,024 px, 1× and 2×) and `iconutil`, and `icon.ico` with `rsvg-convert` and ImageMagick (16–256 px). The tarot card's back is warm black with the logo. `ui::SHADOW_ROOM` (24 px) is the padding a scrolling column keeps for `soft_shadow`: Clean up's three columns and Space's details column use it, and the side columns widen by 12 px so cards keep their size. This release also carries another session's work at the user's request: the files table's always-visible horizontal scrollbar (`results.rs`, with its smoke check) and the release workflow's fix that writes the checksum list outside `dist/` first, so it no longer lists itself.

## 2026-12-15 · Motion

Dia-style motion, all on GPUI's `with_animation`, which draws frames in step with the display (up to 120 fps on ProMotion) and stops drawing when an animation ends. `ui::MOTION` is 280 ms. `ui::enter(id, rise, element)` eases an element in from transparent and `rise` px lower (ease-out quint) each time `id` changes; `ui::leave` fades and sinks it. Both show the element at rest under `ui-smoke`, whose window never advances animations.
- **Tab pill:** one warm pill sits behind the open tab and slides, and resizes, from the tab open before (`Workspace::previous_tab`, set in `open_tab`). Tab widths are computed from the fixed-width Monaspace label and the Clean up badge (`tab_width`), so the pill needs no layout measurement.
- **Toast:** it rises in above the dock (now at `SAFE_BOTTOM`, soft card, no border) and sinks out on Dismiss, its action or the timeout. `Toast` has a `serial` and `leaving`, and `hide_toast` removes it after `MOTION`, so a late timer cannot hide a newer toast.
- **Space details card:** now a soft card, dealt in like a tarot card when the pick changes (`ui::tarot_reveal`, 640 ms; `details_key` hashes the picked file or box). It slides in 72 px from the right showing its back (`card_back`: the rainbow and the logo), turns edge-on and turns face up. GPUI cannot rotate or scale a div, so the turn is drawn: canvas-coloured edges close in from both sides and open again, following a quarter circle (`ui::tarot`, tested by `tarot_card_arrives_back_up_turns_edge_on_then_face_up`), and the back covers the front until the card is edge-on. Each layer runs its own animation with the same timing, started in the same frame. The card's soft shadow stays full width during the turn.
- **Clean up:** switching finding eases the list in, opening a group eases its copies in, and a newly queued item eases into the tray.
- **Elsewhere:** every `ui::modal` (Settings, file details, the Trash preview, terms) eases its dialog in. Popovers (How it works, Columns, History's filter menus) fade in while dropping 6 px (`ui::pop_in`, 180 ms). They move by margin, because they are placed with `top`, which `ui::enter` would override. The existing tab-content fade stays.

Checks on macOS 27.2: rustfmt, strict Clippy with and without `ui-smoke`, 55 unit tests and the full UI smoke run. The smoke window does not animate, so motion was checked in the running app only. Not done: an exit animation for cards being replaced (the old card is swapped out at once), and the findings nav's selected pill does not slide.

## 2026-12-15 · Size bar labels fit narrow windows

The axis under Space's size bar (shown on hover) placed up to seven labels by percentage, so in a half-screen window, where the bar wraps to about 320–460 px, they ran into each other. `space_tab::render` now takes the window width; `axis_width` estimates the bar's width from the scrolling column (the big figure beside it, or full width once it wraps under the 320 px basis), and `fitted_ticks` keeps only the labels that fit left to right with 10 px between them (each label is 6 px a character at 10 px Monaspace). A label that would run past the right end hangs left from its mark. New test: `axis_labels_never_overlap_on_a_narrow_bar`. Checks on macOS 27.2: rustfmt, strict Clippy with `ui-smoke`, the space_tab unit tests and the full UI smoke run. The smoke window is 1,280 px and does not hover, so the narrow case was checked by the unit test only; check it by hand in a half-screen window.

## 2026-12-15 · Breathing logo

The scanning hourglass no longer plays 96 SVG frames with a gaussian blur, which GPUI rasterised one by one on first show (so frames came up blank or late), and it no longer turns the glass over twice per cycle. While a scan or analysis runs, `logo::logo` now fades the bundled logo from full strength to 45% and back every 1.6 s on a cosine, so the loop has no seam. It is the one image that is already loaded, so it always shows, and the rainbow along the window's top edge carries progress. Same signature and callers (the tab pill and the loading screen). New test: `breathes_from_full_to_faint_and_back_without_a_seam`. Checks on macOS 27.2: rustfmt, strict Clippy with `ui-smoke`, the new unit test and the full UI smoke run. The smoke window does not advance animations, so the breath itself was checked only in the running app.

## 2026-12-15 · Floating bars

The tab pill and the dock now float over the page instead of taking rows of their own. The page fills the window (`clinical::render` stacks body, top bar and dock in one `relative` root), and both bars are absolute, with `occlude` on their pills so clicks and hovers do not reach the page underneath. Each bar sits on `ui::canvas_fade`, a canvas-to-clear gradient from the window edge, so content scrolling under it softens instead of being cut at a hard line. Pages keep `ui::SAFE_TOP` (76 px) and `ui::SAFE_BOTTOM` (92 px) clear inside their scroll areas: Space's column and details, Clean up's three columns, and History's list. The files table's row cap is now window height minus both safe areas minus 196 px. The scan rainbow runs along the window's top edge. Move to Trash is no longer a rainbow: it is the one destructive step, so it and the confirming Move are a solid warm red pill (`Variant::Danger`, `ui::DANGER` #d9472f, hover #bf3a24) with a trash icon. Rainbow rings now get their exact half height as the radius instead of `ui::PILL` (Scan: `BAR_HEIGHT / 2`; Check images: `CHECK_HEIGHT` 36 px), and their white centre is an absolute 1.5 px inset (`ring_centre`), so the band is even all the way round; measured on the Scan ring, 3 physical px at the top, bottom, left and right. The band was even, but a 1.5 px gradient on a pill that short still read heavier at its ends, where the darkest blue and orange sit, so Scan in the dock is now a solid warm-black pill (`Variant::Primary` on `WARM_INK`, 36 px), and Cancel scan a ghost pill. The hover-flowing ring (`rainbow_ring_flowing`, `flowing_fill`, `Workspace::scan_hovered`) is gone with it. Checks on macOS 27.2: rustfmt, strict Clippy with `ui-smoke`, and the full UI smoke run, with Space, Clean up and the scrolled files table reviewed in screenshots. Not checked: the 900 px minimum window width, and trackpad scrolling under the bars by hand.

## 2026-12-15 · Warm Clean up tab

The Clean up tab has a softer, warm look (Dia-like, minimal, rounded). Every page now sits on the warm paper canvas (`ui::CANVAS` #f8f5f0, set on the window root in `clinical.rs`; the top bar's line is `WARM_LINE`). Cards float on a faint warm two-layer shadow (`ui::soft_shadow`, `ui::soft_card`, 22 px radius) instead of hairline borders. The queue is the one warm-black card (`WARM_INK`, with `ON_DARK_MUTED`, `DARK_SUBTLE` and `DARK_LINE` inside), because it is where files actually move; its Move to Trash button is white in the rainbow ring, and the confirm Move button is white. Findings are pills with no grey panel behind them; the selected one is a white pill. Copies sit on warm rows (`WARM_SUBTLE`), and Keep, Queue all, Clear all and the image-check buttons are pills. Can go uses warm ink instead of violet. The image-check card dropped its subtitle (the tooltip says it now). The bars follow Dia's layout (`clinical::bars`). On top there is only a small centred white pill holding the logo and the three tabs (the open one on a warm pill), with Settings and Info as borderless round icons in the corner, and no line under it. Search, the open folder and Scan moved to a dock at the bottom: one white pill, at most 680 px wide, with search first, a hairline, the folder as a quiet label, and Scan in the rainbow ring. The wordmark left the bar; the logo stays. Monaspace stays. Checks on macOS 27.2: rustfmt, strict Clippy with `ui-smoke`, and the UI smoke run up to its captures (clean-up, Space, History and start screenshots reviewed). The run then fails at the new sideways-wheel check, which belongs to the uncommitted horizontal-scrollbar change in `results.rs`/`ui_smoke.rs` from another session, not this one; HEAD passes. Not checked: Windows rendering of the shadows, and the bars at the 900 px minimum width (the smoke window is wider). The sideways-wheel smoke check used to scroll at y = 790, where the dock now sits. It now scrolls the page to its end first and points at the rows at y = 420; that fix sits in `ui_smoke.rs` with the uncommitted horizontal-scrollbar work, and with both the full UI smoke run passes. Next: carry the warm tokens to Space and History if the user likes this.

## 2026-12-12 · 0.6.1: One-click signed updates, Clear all, popover layering, tooltip wrapping

`update.rs` can now install as well as check. An installed build (the Windows setup's `unins000.exe` is beside the exe, or a macOS `.app` bundle, in release builds only) shows **Update to x.y.z**. That downloads its own release file (`…-windows-{x64|arm64}-setup.exe` or `…-macos-arm64.zip`) plus `Storage-Clinic-<v>-checksums.txt` and its `.sig` with the system `curl`. It verifies the Ed25519 signature with `ed25519-compact` (new, pure Rust, default features off) against `UPDATE_PUBLIC_KEY`, checks that the list's first line names the version asked for, and compares the file's SHA-256 (`sha2`). Only then does it act:
- **Windows:** runs the setup with `/SILENT /SUPPRESSMSGBOXES /NORESTART /CLOSEAPPLICATIONS`, and quits. The installer has a new `skipifnotsilent` `[Run]` entry that reopens the app.
- **macOS:** unpacks with `ditto` beside the bundle, renames the old bundle aside, moves the new one in (and puts the old one back if that fails), then a `/bin/sh` helper waits for the app to exit, deletes the old copy and `open`s the new one.

The release workflow has a new `sign` job (needs macos and windows) that builds and signs the checksum list with the `UPDATE_SIGNING_KEY` secret. The key pair was generated with OpenSSL; the private key stays outside the repo (see docs/release.md).

Also:
- The Clean up queue has **Clear all**, which runs `remove_cleanup` on every queued id; the smoke run checks it empties the queue.
- The **How it works** popover is `deferred(..).with_priority(1)`, so the page no longer paints over it.
- `ui::with_tooltip` gives tooltips over 40 characters a fixed 320 px width, so they wrap.

Checks on macOS 27.2: rustfmt, strict Clippy with and without `ui-smoke`, Windows-target Clippy, 136 workspace tests and the UI smoke run. New tests:
- `accepts_only_a_correctly_signed_checksum_for_this_version` uses a list signed by `openssl pkeyutl` with a throwaway key, so OpenSSL and the app's verifier agree.
- `hashes_files_and_finds_bundles`
- `swaps_in_the_new_app_and_keeps_the_old_one_aside`

Not checked:
- A real update end to end. That needs the secret set and two releases with this code: install the first by hand, then update to the second.
- Tooltip wrapping on screen; off-screen smoke windows never show tooltips.

## 2026-12-12 · Parallel listing, scan threads setting, reduced JPEG decode

`scan_entries_with_scope` takes a thread count, and walkdir is gone. Worker threads take folders from a shared stack, list each one with a single `read_dir` (its emptiness comes from that same listing, so there is no second read), and send the folder's own entry followed by its files over a bounded channel (64 batches) to the visitor on the caller's thread. A folder's subfolders are queued only after its batch is sent, so a folder always arrives before its contents. The SQLite writer does not depend on order. Cancellation and an early stop release waiting or blocked workers. `scan_entries` and `scan_directory` use 1 thread. Preferences gain `scan_threads` (default `DEFAULT_SCAN_THREADS` = 4, capped to the CPU's threads), with Settings → Scan → Scan threads (Auto, 1, 2, 8) sharing a `count_choices` helper with Image workers. The image check now hashes JPEGs through `jpeg-decoder` (new dependency, default features off) at down to 1/8 size, at least 64 px a side. It falls back to the full decode for CMYK, 16-bit and unsupported JPEGs, and read errors and cancellation still propagate. Checks on macOS 27.2: rustfmt, strict Clippy with and without `ui-smoke`, Windows-target Clippy (`clippy-windows.sh`), 133 workspace tests (new `reduced_jpeg_decode_hashes_like_the_full_decode`) and the UI smoke run. Benchmarks (release, warm cache, 100,000 files): listing at 515k files/s with 1 thread, 1.59M with 4 and 1.45M with 8 (`SCAN_THREADS=n cargo run --release -p scan-engine --example scan_benchmark`). A 12 MP JPEG hashed in 28.7 ms with the full decode and 8.9 ms reduced (`benchmark_reduced_jpeg_decode`, ignored). Not measured: a whole scan including SQLite writes, which may now limit it, a cold cache, or a hard disk.

## 2026-12-12 · Game installs are size-only

Analysis was slow on game folders. Games ship many identical large files, and those pass the size and 16 KiB sample stages, so they get fully hashed and compared; thousands of PNG textures also get decoded, and on Windows each read is also scanned by Defender. The launcher-folder rule (`analysis_exemption`) missed games in custom folders and games chosen directly. The new `scan_engine::GameInstalls` lists each ancestor folder once (cached) and marks it as a game if it holds `steam_api(64).dll`, `steam_appid.txt`, `UnityPlayer.dll`, `GameAssembly.dll`, `.egstore`, `goggame-*.info` or `Engine/Binaries`, or visual novel engine files: Ren'Py (`renpy/` beside `game/`), RPG Maker (`www/js/rpg_core.js`, `js/rmmz_core.js`, `Game.rgss*`), KiriKiri `data.xp3`, NScripter `nscript.dat`/`arc.nsa`, Siglus `SiglusEngine.exe`/`Scene.pck`, Artemis `*.pfs` and YU-RIS `*.ypf`. VN sprites had also filled Similar images with expressions of the same character. `skip_in_analysis` skips files inside one, including folders above the scan root, and `AnalysisReport.games` feeds a note in the analysis summary and toast. Checks on macOS 27.2: rustfmt, strict Clippy with and without `ui-smoke`, 132 workspace tests (new `finds_game_installs_by_engine_files_wherever_they_live` and `finds_visual_novels_by_their_engine_files`; `analysis_skips_game_libraries_but_indexes_them` now covers a Unity game in a custom folder) and the UI smoke run. Not checked: a real Windows game drive, to confirm the speedup.

## 2026-12-12 · Claude connection switch

Settings has a **Claude (MCP)** section: a "Let Claude connect" switch (off by default, saved as `claude_remote`), a status line (on, off or the error) and the `claude mcp add clinical clinical-mcp` command with a Copy button. `clinical_remote::serve` now returns a `Remote` whose drop stops the listener (non-blocking accept polled every 100 ms) and removes the ticket; the app keeps it inside the task that answers commands, so switching off drops both. Also, `show_in_app`, `queue_for_cleanup` and `run_image_check` open the newest saved scan that holds the path (or the newest scan) when none is open, found by a live probe of the installed server against real scans. Checks on macOS 27.2: rustfmt, strict Clippy, workspace tests (new ticket-removal test), the UI smoke run (`settings.png`) and a scripted stdio session of the installed `clinical-mcp` against the running app (16 of 16 checks). The Windows CI run on this branch passed.

## 2026-12-12 · Windows CI and remote hardening

Every Windows CI run since 0.5.0 failed one test, `folder_filter_keeps_files_beneath_the_folder_only`: its fixture used `/` paths while the folder filter's key range is built from `Movies\` on Windows (real scans store `\`). The fixture now joins paths with the platform separator. From a security review of the MCP commit: a suggested file that has exact copies is refused without a keeper instead of falling back to the picked-item route (which could queue every copy), and the remote reads at most 1 MiB per request line, closes connections idle for 2 minutes and serves at most 8 clients. The in-chat approval for moving stays as the user chose; it is logged and every item is revalidated. `compare_scans` now finds the previous scan by id, as two scans can share a millisecond. Checks on macOS 27.2: rustfmt, strict Clippy, workspace tests and the UI smoke run (with a refused keeper-less duplicate); the Windows run is dispatched on this branch.

## 2026-12-12 · MCP integration

New `apps/clinical-mcp` (rmcp 3.13 over stdio) with 14 tools: six that read the scan database (`list_scans`, `scan_overview`, `search_files`, `folder_sizes`, `list_findings`, `compare_scans`) and eight that drive the running app through the new `crates/clinical-remote` loopback remote (token-checked, ticket file 0600). The app answers remote commands on its main thread (`workspace/remote.rs`): status, show a path with a note (Space Map reveal plus a Claude note card in details), show a finding, search a tab, start a scan, run the image check, queue suggestions (`QueueMode::Suggested`, with a "Claude" chip carrying the reason in the queue and Clean up rows) and move the queue after the user's approval in chat, logged to `ai-actions.log` (see `docs/ai-mcp.md`). `plugins/clinical` packages the server for Claude Code with a `/clinical` command and a `clinical-cleanup` skill; `.mcp.json` at the root runs it from source. Checks on macOS 27.2: rustfmt, strict Clippy, workspace tests (remote round trip and token refusal, ticket permissions, read tools against a synthetic two-scan store), a stdio session listing the 14 tools, and the UI smoke run driving show, queue and a refused move through `handle_remote` (`claude-show.png`, `claude-queue.png`). Not checked: a real Claude Code session using the plugin, and a move through the remote (the smoke run avoids the real Trash).

## 2026-12-12 · 0.5.2: MIT licence, Monaspace screenshots

Added an MIT `LICENSE` (bundled fonts and icons keep their own licences), a licence badge, a License section, and Monaspace credits in the README. The README screenshots were recaptured with the showcase run, so they show the Monaspace look. Version bumped to 0.5.2, with a changelog section covering the Monaspace and layout commit `4e8d924`. Checks on macOS 27.2: rustfmt, strict Clippy with and without `ui-smoke`, 124 workspace tests, the UI smoke run and the package tests. Release builds run on the `v0.5.2` tag.

## 2026-12-12 · Toast timing and launch feedback

The analysis toast hides after 6 s instead of 12, with a thin rainbow bar running down meanwhile, and is not shown when analysis finishes while Clean up is open (its findings refresh in place). Open, Reveal and Quick Look now hand the path over on a background thread and show a spinner on the clicked button until the other app has it: on macOS `open` / `open -R` / `open -a "QuickTime Player"` are waited on (up to 8 s), `qlmanage -p` gets about 1.1 s to show its panel, and Windows/Linux, which give no signal, spin for 1.2–1.5 s. While one hand-off runs the other buttons fade and further clicks are ignored (`open_file::LAUNCHING`), so a slow app cannot be started over and over. Each spin lasts at least 450 ms so a click visibly lands. Checks on macOS 27.2: rustfmt, strict Clippy with and without `ui-smoke`, workspace tests and the UI smoke run. Not checked by hand: the spinner timing against real cold app starts.

## 2026-12-12 · Monaspace, page margins, chained table scroll

The bundled font is now Monaspace (SIL OFL 1.1, `assets/fonts/OFL-Monaspace.txt`, copied from the locally installed `font-monaspace` cask; Plus Jakarta Sans removed): Argon is the theme's family, Radon sets `ui::title` and `ui::heading`, and Krypton the Space Map card and treemap labels. Space and Clean up take a side margin from the window width (`ui::page_gutter`: 3.5%, at least 20 px, and centred past 1,440 px); their side columns widen by it so the findings, queue and details keep their size. The files table's rows are capped to fit the window (window height minus 330 px) and a capture-phase wheel handler (`results::chain_scroll`) moves the page first until the table reaches the top, then the rows; going up, the rows return to their top before the page moves. Labelled nested map folders get 5 px padding and a 19 px header, and nested labels sit 6 px in and 3 px down. Checks on macOS 27.2: rustfmt, strict Clippy with and without `ui-smoke`, workspace tests and the UI smoke run. Radon also sets the big figures (Can go, folder size, Frees) and the Clinical wordmark; Monaspace Neon (Regular and Medium, bundled) sets file paths in the details panel, inspector, group copies and the files table's folder line. Not checked by hand: the chained scrolling with a trackpad or mouse wheel.

## 2026-12-12 · README rewrite with demo screenshots

The README now follows well-regarded app READMEs (Ice, IINA, Maccy, czkawka, LocalSend): a centred icon, tagline and badges, a hero screenshot, a feature gallery, a download table with Gatekeeper and SmartScreen steps, a "Safe by design" section, FAQ, and a short build section. The screenshots come from a new demo mode, `ui_smoke/showcase.rs`. It runs when `STORAGE_CLINIC_SHOWCASE` names a new folder, writes a lifelike home folder there out of sparse files (about 56 GiB logical, almost nothing on disk) plus drawn JPEG photos, scans it, and saves its shots under `target/ui-smoke/showcase/`. Bordered 1600 px copies live in `docs/screenshots/`. Checks on macOS 27.2: rustfmt, strict Clippy with `ui-smoke`, a showcase run (14 s), the regular UI smoke test, and the README rendered through GitHub's markdown API and checked in headless Chrome. The demo folder (`/Users/Shared/maya`) was deleted afterwards.

## 2026-12-12 · 0.5.0: Image check card, History months, stretched capacity bar

Clean up's left column gains an **Image check** card (`clean_tab::image_check`): when the open scan was last checked, Check images / Check again (runs `start_analysis`), and live progress with Stop. History adds From and To month dropdowns (`month_key` as `year * 12 + month - 1`; picking keeps the range ordered) and a back-to-top button on its own `ScrollHandle`. Space's header now shows the scanned folder's size with disk used/total/free in a tooltip; the bar uses a broken-axis `Scale` (folder at least 60% of the width in even steps, other used data and free space squeezed but at least 8% each) with quarter ticks under the folder and ticks at used and capacity, shown only while hovering the bar (`group_hover`). Version bumped to 0.5.0 with a rewritten changelog section. Checks on macOS 27.2: rustfmt, strict Clippy with and without `ui-smoke`, workspace tests (new `scale_tests` and `month_keys_read_as_month_and_year`), the schema and package tests, and the UI smoke run. Not checked by hand: the hover ticks and History's back-to-top.

## 2026-12-12 · Per-tab search, History filters, back to top

The top-bar search belongs to the open tab: Space keeps the file search, Clean up and History each have their own input (`Workspace::search_input`), and typing on one no longer switches tabs or touches another. Clean up's search goes to the store: duplicate and similar-image groups with a matching path, matching empty folders and matching candidates (`*_matching` queries, `visit_cleanup_candidates` takes the search); the findings totals stay unfiltered. History groups entries into one card per month under a "December 2026" heading and filters by scanned root folder (scans of it and items moved from inside it) and by the file type of moved items (scans hide while a type is chosen), plus its own search; filters apply to the loaded pages. The files table shows a back-to-top button once its rows are scrolled. The tab fade is skipped in the `ui-smoke` build: the headless window never advances it, which had left tab captures after the first blank. The smoke run checks that Clean up's search narrows its groups without touching Space's, and captures `clean-up-search.png`, `history-filtered.png` and `files-scrolled.png`. Checks on macOS 27.2: rustfmt, strict Clippy with and without `ui-smoke`, workspace tests, the schema test and the UI smoke run. Not checked by hand: the back-to-top button (below the fold in the smoke window) and typing in each tab's search.

## 2026-12-12 · Moved items leave Clean up

Clean up and the files table read the saved scan, so items moved to the Trash stayed listed and a second click failed with "os error 2". The file, duplicate, similar-image and empty-folder queries now leave out paths the cleanup journal holds as moving, trashed or restoring since the scan began; group counts are recomputed and a group with one copy left drops out. After a move, restore or reconcile, Clean up and the files table reload. A restored item comes back. Files inside a folder moved from Space still show until the next scan. Checks on macOS 27.2: strict Clippy, workspace tests (new `moved_items_leave_the_lists_until_restored`), the schema test and the UI smoke run.

## 2026-12-12 · Clean up: hints, similar images, fixed side panels

Clean up keeps the findings nav and the queue tray fixed and scrolls only the list. Each finding has a one-line how-to under its title, and every checkbox and Keep pill names its effect in a tooltip. Similar images can now be queued: Keep appears on their images too (the largest is kept by default), ticking the group queues the rest, and every copy in an open group, exact or similar, has its own checkbox. Similar images are queued through `job::prepare_chosen` as your own picks (`Workspace::queue_picked`), like Move to Trash in Space, because they carry no verified-copy or candidate evidence; the move is still confirmed and rechecked. The UI smoke run now queues an exact group, an empty folder and a similar-image group and asserts each lands in the queue (`clean-up-queued.png`, `clean-up-similar.png`). An empty folder in a protected location stays unqueueable; its checkbox is faded with the reason in a tooltip. Checks on macOS 27.2: strict Clippy with and without `ui-smoke`, workspace tests and the UI smoke run.

## 2026-12-12 · Duplicate groups tick from closed, and the hourglass drains down

A closed exact-duplicate group's checkbox used to be disabled until the group was opened and a copy picked, so Clean up looked unresponsive. Ticking it now opens the group, keeps the oldest copy (creation, then modification time, then path; the user can still pick another with Keep) and queues the rest through the same `queue_cleanup` checks. Opening a group also preselects that keeper. The UI smoke run ticks a closed group and asserts its other copy is queued (`clean-up-queued.png`). The logo's second half now maps sand into the turned-over glass, so every pass drains downward. Checks on macOS 27.2: strict Clippy with and without `ui-smoke`, the logo test and the UI smoke run.

## 2026-12-12 · Details buttons, Quick Look on video, faster image checks

The details panel's actions are one centred row of 32 px tinted icon buttons (Details blue, Open green, Reveal violet, Quick Look amber, Move to Trash red), each named in a tooltip; tooltips now show after 180 ms instead of GPUI's 500 ms. Stats are back to the small `ui::stat`. The logo animation lost its middle stream line. `qlmanage -p` aborts inside AVKit on movies (crash reports `qlmanage-2026-12-12-*.ips`, `-[AVPlayerItem setHighlightedTimeRanges:]`), so Quick Look on video and audio opens QuickTime Player instead. Slow similar-image checks and a slow Cancel in `cargo run` came from unoptimized image decoders (each worker finishes its current decode before it stops); the dev profile now builds `image`, the zune decoders, png, webp, tiff, gif and their inflaters at opt-level 3, as it already did for sha2. The UI smoke run, which analyses the fixture's images, dropped from about 19 s to 9 s. Checks on macOS 27.2: strict Clippy, workspace tests and the UI smoke run. Not checked by hand: Quick Look on an .mp4, and Cancel on a large photo folder.

## 2026-12-12 · Clinical polish

Top-bar controls share a 36 px height; Scan has a glasses icon and its rainbow ring flows while hovered (`ui::rainbow_ring_flowing`, colours from the cyclic `ui::rainbow_at`). `logo.rs` animates the hourglass while a scan or analysis runs: 96 pre-rendered SVG frames of sand draining and the glass turning over, looping seamlessly. Before any scan, Space and Clean up show a dashed drop area (`ExternalPaths` drop or click to pick a folder); while indexing, the content shows a loading screen with the large hourglass, live counts and a running bar. Tabs fade and rise in over 220 ms. Analysis always ends with a toast, and a toast with a page opens it when clicked anywhere. The files table appends the next 1,000 rows ("Show 1000 more") instead of replacing the page, and keeps rows on screen during reloads, so the view no longer jumps. The details panel is pinned beside the scrolling Space column, with larger stats and small icon buttons (Open, Reveal, Quick Look, Move to Trash, All details). Hovering a Space Map box draws a flowing rainbow ring (gradient strips and one-colour corner arcs, repainted with `request_animation_frame` while hovered). Checks on macOS 27.2: rustfmt, strict Clippy, workspace tests (including the logo frame test) and the UI smoke run with new `start.png` and `scanning.png`. Not checked by hand: the hover animations, drag and drop, and the tab fade.

## 2026-12-11 · Clinical only, hand-built UI

Workbench and Amber Deck are gone (`deck.rs`, the sidebar layout and the theme picker); Clinical is the only theme and look. `workspace/ui.rs` holds hand-built components and tokens taken from `docs/design/clinical.html` (the approved canvas): hairline cards, 10 px controls, segmented controls, chips, switches, checkboxes, stat cells, tone chips, ⓘ hints, the rainbow ring, meter and bar (drawn as two-stop gradient segments because GPUI gradients take two stops), the search box and the dialog. `clinical.rs` is the shell: logo, tabs with a findings badge, the file search (⌘K / Ctrl K via the `FocusSearch` action), folder button, Scan, Settings and a "How it works" popover. Settings is custom (Smart scope, exclusions, analysis after scan, image workers, Run analysis now, version and Check for updates). Tab bodies live in `space_tab.rs` (capacity header, restyled deep treemap with breadcrumbs, a custom virtualized files table with column picker, sort arrows, type/age/duplicate chips, folder scope backed by a new `FileFilter::folder` key range in scan-store, and a details panel), `clean_tab.rs` with `review/findings.rs` (findings nav with "Can go", per-rule rows, queue checkboxes, kept-copy pills, queue tray with inline confirm) and `history_tab.rs` (scans and moved items in one list with inline Restore). Move to Trash, Terms and File details use the custom dialog. Long explanations moved into tooltips; skipped-entry and incomplete-analysis notices stay visible on Clean up, as AGENTS.md requires. Checks on macOS 27.2: rustfmt, strict Clippy (with and without `ui-smoke`), workspace tests, `test_schema.py` and the UI smoke run; the screenshots were compared with the canvas. Not exercised: queueing, Move, Restore and Load more by hand, and a real 1,000-row folder. Known gaps: big figures are solid violet (GPUI cannot fill text with a gradient), the treemap selection ring is single-colour, exact duplicates queue only from an open group, and the details dialog opens on double-click.

## 2026-12-11 · Clinical layout

New default theme `Clinical` (light, `themes/storage-clinic.json`) with its own layout in `workspace/clinical.rs`: a top bar (hourglass logo `assets/brand/clinical.svg`, three tabs, scan status, Choose folder, Scan, Settings, an info tooltip) over three tabs. Space = disk and type cards, Space Map (640 px frame) and the file table; Clean up = Review beside the Cleanup Queue; History = Scan History beside Recovery History. Settings is a dialog reusing Overview's scope, exclusions and analysis cards, plus theme and Check for updates. Workbench and Amber Deck are unchanged and still selectable. The file table now has a Columns menu (Name, Size, Share of scan, Kind, Modified by default; Created, Location, Finding optional; saved as `file_columns` in preferences), header sorting for Name, Size and Modified through the store, and 1,000 rows per page (was 100); it virtualizes and scrolls on both axes. The Space Map size list is now a `uniform_list` with no 300-row cap. Checks on macOS 27.2: rustfmt, strict Clippy (with and without `ui-smoke`), the workspace tests and the UI smoke run, whose `clinical-*.png` screenshots show every page. Not checked by hand: the Settings dialog, the Columns menu, header sorting and a real 1,000-row folder in the running app. Plus Jakarta Sans (SIL OFL 1.1, static Regular/Medium/SemiBold/Bold from github.com/tokotype/PlusJakartaSans, licence in `assets/fonts/`) is embedded, registered at startup and set as Clinical's `font.family`; Workbench and Amber Deck pin `.SystemUIFont`. The workspace root repeats the theme font so offscreen smoke windows, which have no Root, show it; the smoke screenshots now render in Plus Jakarta Sans. The app and package are still named Storage Clinic outside the Clinical top bar.

## 2026-12-11 · Analysis toast

`finish_analysis` raises a workspace toast (`Workspace::show_toast`) when analysis finishes uncancelled with at least one duplicate or similar-image group. The toast has an Open Review button, which only switches page because Review already holds that scan's groups, and a Dismiss button. A timer task hides it after 12 seconds. The UI smoke run now asserts the toast and saves `analysis-toast.png` before dismissing it. Checks on macOS 27.2: strict Clippy (with and without `ui-smoke`), the workspace tests and the UI smoke run. Not checked by hand: the 12-second timeout and the button in the running app.

## 2026-12-11 · Open, Quick Look, thumbnails and Space Map search

`workspace/open_file.rs` adds Show in Finder/Explorer (`reveal_path`), Open (`open_with_system`) and, on macOS, Quick Look (`qlmanage -p` on the absolute scan path) to the Files inspector, the File details dialog and the Space Map inspector. Open is disabled for 36 code-running extensions (`.app`, `.exe`, `.sh`, `.command`, `.reg` and others), and a file with an executable bit is revealed instead of opened. Images get a bounded background thumbnail via `image_preview`, as in Review. Space Map's Find by name filters the size list and flags matching treemap tiles at every depth: one pass over the tiles, recomputed only when the query or layout changes. Matches are ringed and other files fade back.

Checks on macOS 27.2: rustfmt, strict Clippy (with and without `ui-smoke`), the Windows lint, the workspace tests (new: extension guard, deep match counts) and the UI smoke run, which adds `amber-deck-search.png`. Screenshots show the ringed match and the details buttons. Not checked by hand: clicking Open, Show in Finder and Quick Look in the running app, the image thumbnail (the smoke run opens a video's details), and the Windows behaviour.

## 2026-12-11 · Deep Space Map treemap

`ScanStore::space_tree` reads a folder's file rows in key order, keeping a stack of open folders, and builds the whole subtree in one pass. Entries under a size floor (the folder's total / 50,000) fold into their parent's `small_bytes`, so the tree only holds what can be drawn. `space_map/deep.rs` squarifies every level into one flat tile list, cached by map id until the tree or the map size changes. It paints one quad per tile on a canvas, with labels on at most 300 tiles. Hit tests scan the tiles backwards, so the deepest box under the mouse wins. Clicking opens the deepest folder holding the box, and clicking a top-level file selects it. The old nested sub-boxes (`load_nested`, `nested_blocks`) are gone; the styled top-level boxes remain as the loading fallback.

Checks on macOS 27.2 (Apple Silicon): rustfmt, strict Clippy and the workspace tests passed, including the new `space_tree` store test and the deep layout and hit-test tests. The UI smoke run passed; its screenshots show the nested frames in both themes and the Amber Deck mini-map. Release benchmark on 1M synthetic files: `space_tree` at the root took 376 ms with the floor and 427 ms without, against 376 ms for `folder_summary`. Still unchecked: a real large scan with tens of thousands of boxes (frame time and hover feel), and the Windows build, where path keys are UTF-16 but are still read in key order.

## 2026-11-22 · 0.4.0 development release

Bumped the workspace to 0.4.0 and tagged `v0.4.0`. On macOS 27.2 (Apple Silicon, Rust 1.100.0): fmt, Clippy (with and without `ui-smoke`), **115 Rust tests**, the SQLite schema tests, the packaging tests, the UI smoke run and the Windows lint all passed. `target/packages/Storage-Clinic-0.4.0-macos-arm64.zip` was built with `.github/scripts/package.py` and passed `verify_package.py` for 0.4.0 / macos-arm64. It is unsigned and not notarized. It is published as the GitHub pre-release `v0.4.0` with that zip attached.

After the release, Windows CI (red since `a6b0880`) was fixed in three test-only commits: the path-traversal test builds `..` as text because `Path::join` resolves it inside verbatim `\\?\` paths; the Space Map store test writes fixture paths with native separators; and timestamp tests step by 100 ns, the Windows clock resolution. Windows x64 and macOS CI both pass on `16ed464`; the `v0.4.0` tag stays on the release commit. Still open: native macOS Trash acceptance, including a non-empty folder; the Windows runtime and package; and opening the theme menu by hand.

## 2026-11-22 · Treemap shadows and gradients

Follow-up: boxes are rounder (12 px, sub-boxes 8 px) and float with a softer, deeper shadow; the map and its gaps use the app background colour. A folder's sub-boxes sit together in one rounded holder in the app background colour with 3 px of space inside its edge and 1.5 px around each sub-box (1.5 px gutters between top-level boxes). Corner radii shrink to a third of a box's shorter side, so small boxes stay boxes instead of pills or dots; boxes under 3 px are left out, and a holder is skipped when its contents would have less than 40×24 px. Names are bold in full ink and sizes are the same ink dimmed, like provinces on a map, instead of a ring around each child.

Treemap boxes and sub-boxes drop their borders: each sits in a small gutter with rounded corners and a soft drop shadow, and the selected box gets a ring. Every box is filled with its type colour as a fixed top-left-to-bottom-right gradient (`box_fill`) instead of being shaded by size, so neighbours of similar size stay distinct; sub-boxes use their own entries' type colours. Checks: fmt, Clippy (with and without `ui-smoke`), workspace tests, UI smoke run with screenshot review of both themes, Windows lint.

## 2026-11-22 · Per-theme palettes, labelled boxes, theme picker, active years

- **Palettes.** File-type colours now follow the theme: Amber Deck uses "Ember" (rust, ochre, sage, wine) with dark labels; Workbench uses "Slate jewel" (deeper blue, teal, plum) with light labels. `AppTheme::apply` records the active palette for `type_color` and `on_type_color`.
- **Box labels step by step.** Treemap blocks and their sub-boxes show name and size, then only the name, then only the file-type icon, then nothing, as they get smaller (`BoxLabel::fits`). Sub-boxes now carry their entries' names; their size shading is lighter so labels stay readable on both palettes.
- **Theme picker.** The two theme buttons are one small swatch button (the theme's background with an accent dot) that opens a menu of both themes with swatches and a check on the current one; it opens upward in the Workbench sidebar and from the right in the Amber Deck top bar. Not opened by hand yet.
- **Footer transport bar.** Without a file selected it now shows how much of the scan the open folder holds (it stayed at 0 before, since opening a folder clears the selection), and its track uses the border colour so it is visible.
- **Active years.** The footer's year graph shows only years holding at least 2% of the busiest year's bytes, the latest ten.

Checks: fmt, Clippy (with and without `ui-smoke`), **115 tests** (new: box label steps and active years), UI smoke run with screenshot review of both themes, Windows lint.

## 2026-11-22 · Footer stats, nested treemap, no sample results

- **No sample results.** Scan Results starts empty with "No scan yet" instead of example files; the table test builds its own synthetic rows.
- **Footer after the design.** A transport row shows logical size up to and after the selection with a cursor (entries play largest first), the cleanup queue's count and size, and the scan volume's disk use and free space (a live `volume_space` query on the scan root). Below it: size by modified year, a new types-in-this-folder chart, the design's centred waveform of entries (played up to the selection, the rest dimmed) and the mini treemap. Bar heights are fractions of the graph area, so the graphs grow and shrink as the footer divider is dragged; the footer now opens at 220 px (140–520). The queue loads at startup so the footer is right from the first frame.
- **Nested treemap.** The 12 largest folders in view are totalled one level down in the background (one `folder_summary` each) and drawn as unnamed sub-boxes inside their block, shaded by size (largest lightest), under the block's name and size. Blocks smaller than 56×72 px stay plain. Opening another folder discards the pending totals.

Checks: fmt, Clippy (with and without `ui-smoke`), 114 tests, UI smoke run with screenshot review of both themes, Windows lint. Not verified by hand: dragging the footer divider (the smoke run renders the default height only), and the nested-totals delay on a 1M-file scan (expected about 12 × 19 ms from the folder-totals benchmark).

## 2026-11-22 · Files row actions and details dialog

Every saved-scan row in Files has a Details (ⓘ) and a Move to Trash button. Details opens a dialog with the inspector's facts (full path, size, type, dates, risk, cleanup and duplicate evidence) and its own Move to Trash; in Amber Deck clicking a row opens it too, replacing the stacked inspector. Workbench keeps the side inspector. The Trash and details dialogs share `trash::modal`. The table reloads its columns when the action column appears. The UI smoke test opens the details dialog, then Move to Trash from it, and saves `amber-deck-file-details.png`. Checks: fmt, Clippy (with and without `ui-smoke`), 114 tests, UI smoke run with screenshot review, Windows lint.

## 2026-11-22 · Move to Trash from Files, Tree and Map; Review redesign

- **Move to Trash anywhere.** Files has a Move to Trash button for the selected file; every Tree row has a trash icon; the Map inspector has a button for the selected entry or open folder (never the scan root). Each opens one dialog in both themes. The item is inspected first (`cleanup::job::prepare_chosen`); a folder shows its size, file and folder counts, its eight largest files and any links or read-only items inside. Confirming records the item in the cleanup journal and moves only it (`execute_chosen`, `CleanupSession::claim_one`), leaving anything already queued for its own confirmation. It then appears in Recovery History with the usual restore.
- **Non-empty folders in the cleanup engine.** `cleanup_engine::inspect_contents` walks a folder without following links and fixes a digest of every entry's relative path, kind, size, modified time and Unix inode in `Snapshot.sha256`. Any change between the preview and the move fails revalidation, and the Trash copy must match the same digest. Cloud placeholders anywhere inside are refused; risk applies to the chosen item. Empty folders keep no digest, and `prepare` now refuses a folder indexed as empty that has gained entries.
- **Review.** Groups are compact tiles above the group's table; rows line up File (name, full wrapping path, evidence, Keep/Queue), Size, Modified and a coloured risk chip, with a thumbnail for duplicates and similar images and a summary such as "2 copies of 878.9 KiB · keeping one frees up to 878.9 KiB". Empty folders are one full-width list with full paths and a small Queue button. Queueing stays on Review and shows the result with an Open Cleanup Queue button.
- **Amber Deck.** Long names in Review and Tree rows end in an ellipsis instead of running into the Size and risk columns. A 12 px gap separates the two panels. Files stacks its inspector under a fixed-height table and wraps its toolbars, so nothing is clipped in the narrow panel. Tree columns are narrower.

Checks on macOS 27.2: fmt, Clippy (with and without `ui-smoke`), **114 tests** (new: folder evidence and the chosen-folder flow with a fake Trash, including a change after preview and restore), the UI smoke test (now opening the Trash preview on a folder and capturing Review tabs in both themes) with screenshot review, and the Windows lint. Not verified: a real macOS Trash or Windows Recycle Bin move of a folder, and hover states by hand.

## 2026-11-22 · Colour file-type icons

Bundled 51 SVGs from Material Icon Theme (MIT, licence copied beside them) in `apps/desktop/assets/file-icons`, served by `AppAssets` from `file_icons.rs`. Files map by name (Dockerfile, lockfiles, Git files) or extension (images, video, audio, Office formats, archives, disk images, installers, about 30 languages, configs, fonts, keys, 3D) to an icon, with a generic document icon otherwise and a folder icon for folders. Space Map rows and the Results file list show them. The downloaded SVGs were checked for scripts, event handlers, foreign objects and external links before bundling: none found. Checks: fmt, Clippy (with and without `ui-smoke`), workspace tests, UI smoke run with screenshot review, Windows lint.

## 2026-11-22 · Known system files in risk evidence

Added `scan-engine/src/system_files.rs`, a by-name table of OS-generated files. **Managed** files are now Protected with a specific reason: `.localized` (Finder display name), `desktop.ini`, custom folder and volume icons, Spotlight, FSEvents, per-volume Trash, document revisions, Time Machine markers, Windows paging, hibernation and swap files, registry hives and their logs, Recycle Bin, System Volume Information, boot manager, Linux `lost+found` and `.Trash-*`. **Regenerated** metadata gets a new `RiskTier::Low` ("Low risk · recreated by the system") and appears as a cleanup candidate: `.DS_Store`, `._` AppleDouble files, `Thumbs.db` and variants, KDE `.directory`, `.apdisk`. Protected locations and read-only files still outrank a Low name. Checks: Clippy, **111 tests** and the Windows lint passed.

## 2026-11-22 · Amber Deck design review fixes

- **Navigation bug fixed.** Buttons such as Open Review and View results set the page directly, but Amber Deck panels ignored pages they did not host, so nothing changed. `Workspace::show_page` now routes every navigation to the panel that hosts the page (Map, Overview, Review on the left; Files, Tree, Queue, Recovery, History on the right), and all 11 call sites use it. The UI smoke test checks the routing.
- **Clear active states and contrast.** Panel tabs are custom: the active tab is amber, bold and underlined; others are muted until hovered. Both themes now give selected buttons a distinct fill (Amber `#6b5210`, Workbench `#4b4380`), lift default buttons off the panel, and strengthen borders.
- **Icons.** Tabs, top-bar actions, chips, breadcrumbs and Space Map rows (folder or file, tinted by type) use Lucide icons. Seven icons outside GPUI Kit's default bundle are embedded through `apps/desktop/src/assets.rs` (`icon_assets!`), so they no longer render blank.
- **Long text.** Space Map breadcrumbs show the root and each folder separated by `›`, with the current folder highlighted and the full path wrapping underneath. Scan paths in the top bar, Results header, inspector and footer caption wrap (line clamp) instead of being cut off. "1 duplicate group" is singular.

Checks on macOS 27.2: fmt, Clippy (with and without `ui-smoke`), **110 tests**, the UI smoke test with screenshot review, and the Windows lint all passed. Not verified: hover and pressed states by hand, and both themes at the 900×520 minimum window size.

## 2026-11-21 · Wider smart scope, cloud placeholders and developer caches

Extended `scan_scope.rs` with the agreed rule set:

- **Project folders skipped in broad scans** now also cover `bower_components`, `jspm_packages`, `.vite`, `.expo`, `.docusaurus`, `.angular`, `.yarn/cache`, Python `.nox`/`.hypothesis`/`.eggs`/`.ipynb_checkpoints`/`*.egg-info`, Android `.cxx`, `.kotlin`, Flutter `build` (beside `pubspec.yaml`), Ruby `vendor` (beside `Gemfile`), Elixir `_build`/`deps` (beside `mix.exs`), Haskell `.stack-work`, Zig caches, CMake output, and game-engine projects: Unity `Library`/`Temp`/`Obj`/`Logs` beside `ProjectSettings`, Unreal `Intermediate`/`DerivedDataCache`/`Saved` beside a `.uproject`, Godot `.godot`/`.import` beside `project.godot`. Generic `dist`/`build`/`out` without a marker stay indexed.
- **Left out of duplicate and similar-image analysis** (still sized): online-only cloud files (macOS `SF_DATALESS`; Windows offline/recall attributes) so analysis never triggers downloads; more game data (Rockstar, Heroic, Lutris, `.minecraft`, shader caches, Wine/CrossOver/Proton `drive_c` prefixes); VM and disk images (`.vmdk`, `.vhd(x)`, `.qcow2`, `.vdi`, `.hdd`, `.sparseimage`, `.sparsebundle`, `Docker.raw`); iOS device backups (`MobileSync/Backup`); Photos libraries; and shared developer caches.
- **Regenerable developer caches** (`regenerable_cache`, `ScanStore::regenerable_caches`): npm, pnpm, Yarn, Cargo registry and Git checkouts, Gradle, Maven, pip, Go modules, Homebrew downloads, Xcode DerivedData and device support, simulator caches, Android system images. Overview shows a card with their total and the largest caches.

| Check (macOS 27.2, Rust 1.100.0) | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` (and the app with `--features ui-smoke`) | Passed |
| `cargo test --locked --workspace` | **110 passed**, 0 failed, 7 ignored (new: engine/language folders, exemptions, cache roots, cache totals) |
| `cargo test --locked -p storage-clinic --features ui-smoke --test ui_smoke` | Passed; now also checks Overview found the fixture's npm cache |
| `sh .github/scripts/clippy-windows.sh` | Passed |

**Not verified:** real iCloud/OneDrive placeholder files (the flags are read from the OS but no placeholder fixture exists), Windows and Linux cache locations on real machines, and how large real caches look on a developer's home folder.

## 2026-11-21 · Smart scope, separate analysis, bento Overview, resizable Amber Deck

**Smart scope** (`scan-engine/src/scan_scope.rs`, on by default). A broad scan no longer indexes regenerable project internals: `.git`, `node_modules`, web build caches, Python caches and virtual environments (with `pyvenv.cfg`), Rust `target` (beside `Cargo.toml`), Gradle, CocoaPods, vendored Go/PHP, Terraform and .NET `bin`/`obj` (beside a project file). Choosing a folder inside a Git project scans it in full. Each skipped folder is reported (`ScanEntry::ScopedOut`) and counted in Overview. Game libraries (Steam, Epic, GOG, Xbox, Riot, EA, Ubisoft, Battle.net), app bundles and system folders below the chosen folder are indexed for size but left out of duplicate and similar-image analysis. Smart scope can be turned off in Overview.

**Analysis runs after the index is saved.** Indexing commits the scan straight away, so Results, Space Map and history are usable immediately. Analysis then reopens the saved index (`ScanStore::begin_analysis`), clears earlier groups and writes new ones in its own transaction. Overview shows a three-step pipeline with live progress (duplicate candidates checked out of the total, images compared, groups found, files skipped in games/apps/system folders), **Cancel analysis**, **Run analysis again**, an image-worker count (1 to the number of cores, default 2) and **Analyze after each scan**. These preferences are saved in a `preferences` file beside the database. Duplicate checks stay single-threaded because they are bound by disk reads. While analysis runs, new scans and cleanup are blocked so they cannot wait on its write lock. Re-running analysis renumbers duplicate groups; queued cleanup items are revalidated before any move, so a stale group fails safely.

**Overview** is now a bento dashboard: scan hero with large stats, disk usage bar showing the scanned folder's share, analysis pipeline, storage-by-type stacked bar, findings tiles, smart-scope card, exclusions, then recent scans.

**Amber Deck** panels and footer are resizable (GPUI Kit resizable groups); the footer fills its row, and the left panel scrolls.

| Check (macOS 27.2, Rust 1.100.0) | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` (and with `--features ui-smoke` for the app) | Passed |
| `cargo test --locked --workspace` | **106 passed**, 0 failed, 7 ignored (new: smart-scope traversal, scope rules, re-run analysis, game-library exemption) |
| `cargo test --locked -p storage-clinic --features ui-smoke --test ui_smoke` | Passed; checks auto-analysis found the copied movie and smart scope skipped `node_modules` and `.git`; screenshots reviewed |
| `sh .github/scripts/clippy-windows.sh` | Passed |
| `python3 -B crates/scan-store/tests/test_schema.py` | Passed |

**Not verified:** analysis progress while it is running was not captured on screen (the smoke run waits for it to finish), dragging the Amber Deck dividers, Windows game-library paths on a real machine, and smart-scope speed on a real drive.

## 2026-11-21 · Headless UI smoke test and faster folder totals

**UI smoke test.** `cargo test --locked -p storage-clinic --features ui-smoke --test ui_smoke` starts the app binary in an off-screen window (GPUI `VisualTestAppContext` with the real macOS platform), scans a synthetic home folder, opens all seven pages in both themes, checks Space Map totals and folder navigation plus the footer's year data, and saves 15 screenshots to `target/ui-smoke/`. Rendering goes to a Metal texture, so no screen recording permission is needed. The binary runs the check itself because macOS requires the platform on the main thread, which libtest does not give tests. The `ui-smoke` feature is off in normal builds; `STORAGE_CLINIC_DATA_DIR` (new, also useful for trial runs) keeps the run away from real app data, and the run refuses to start without it.

Reviewing the screenshots found and fixed three Amber Deck issues: the left Map panel's treemap collapsed to zero height (now `flex_shrink_0`), a single modified year stretched across the whole chart (bars capped at 48 px), and the footer took so much height that the Files table was hidden (now one compact row, and the left panel scrolls). The status chip now pluralises correctly.

**Folder totals.** Space Map now reads only the rows beneath the opened folder with a primary-key range on the stored path bytes. On 1,000,000 synthetic files in a release build: root 0.35 s (all rows), top-level folder 198 → 19 ms, leaf folder 191 → 1.2 ms. A name-prefix sibling (`Moviesx.txt` beside `Movies`) is covered by the folder totals test.

| Check (macOS 27.2, Rust 1.100.0) | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | Passed |
| `cargo clippy --locked -p storage-clinic --all-targets --features ui-smoke -- -D warnings` | Passed |
| `cargo test --locked --workspace` | **101 passed**, 0 failed, 7 ignored (new ignored: 1M-file folder totals benchmark) |
| `cargo test --locked -p storage-clinic --features ui-smoke --test ui_smoke` | Passed in 17 s; 15 screenshots reviewed |
| `sh .github/scripts/clippy-windows.sh` | Passed |

**Windows CI test failure (from the pasted job log).** `directories_must_stay_empty_and_paths_must_be_absolute` failed on Windows: `canonicalize` returns verbatim `\\?\C:\…` paths, whose components keep `..` and `/` inside ordinary names, so `validate_ancestors` accepted `…\empty\../empty`. On Windows it now also rejects any raw `.` or `..` segment split on `/` or `\`. Verified only by macOS tests and the Windows lint; Windows CI must confirm, and `cargo test` stops at the first failing test target, so later Windows targets have not run since `7c4352d`.

**Still not covered:** clicks are driven through workspace methods, not simulated pointer events; the real Trash and restore round trip; Windows rendering and acceptance; keyboard and screen reader checks. The UI smoke test is not in CI yet: GitHub's macOS runners' Metal support needs a trial run.

## 2026-11-21 · Amber Deck layout

Choosing **Amber Deck** now switches the whole window to the rox-style layout from the canvas design instead of recolouring the sidebar layout. A top bar shows the scan status, duplicate and similar-image counts, Choose folder / Cancel scan, Scan again and the theme switch. The left panel switches between Map (treemap + inspector), Overview and Review; the right panel between Files (Scan Results), Tree (Space Map list), Queue, Recovery and History. Every panel reuses the existing page renderer, so behaviour matches Workbench. The footer graphs show logical size by UTC last-modified year (`ScanStore::modified_years`), a clickable strip of the open folder's entries by size, a small treemap, and a caption for the selection. Space Map follows the scan open in Scan Results while Amber Deck is shown.

| Check (macOS 27.2, Rust 1.100.0) | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | Passed |
| `cargo test --locked --workspace` | **101 passed**, 0 failed, 6 ignored (new: bytes by modified year) |
| `sh .github/scripts/clippy-windows.sh` | Passed |
| `cargo run --locked -p storage-clinic` | Launched; no errors logged |

**Not verified:** how either layout looks (the agent has no screen capture), panel sizing at the 900×520 minimum window, and Windows behaviour.

## 2026-11-21 · Space Map and two themes

Added a **Space Map** page and a saved **Workbench / Amber Deck** theme switch, following the canvas design. `ScanStore::folder_summary` totals a folder's direct children from saved native paths (bytes, files, main type) plus the folder's type breakdown; like `file_types` it reads every file row per call, marked with a ponytail note for per-folder totals saved at scan time if large scans need it. The page shows a WizTree-style list (up to 300 rows) with % of folder bars, a squarified treemap (up to 60 blocks), breadcrumbs, Up one folder, and an inspector. Both themes are GPUI Kit dark theme configs in `apps/desktop/themes/storage-clinic.json`; the choice is saved as a `theme` file beside `scans.sqlite3`. Amber Deck currently changes colours only; its rox-style layout and footer graphs are the next task.

| Check (macOS 27.2, Rust 1.100.0) | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | Passed |
| `cargo test --locked --workspace` | **100 passed**, 0 failed, 6 ignored (new: folder totals per level, treemap tiling) |
| `sh .github/scripts/clippy-windows.sh` | Passed |
| `cargo run --locked -p storage-clinic` | Launched; no theme load errors logged |

**Not verified:** visual review of both themes and the Space Map page (no screen capture available to the agent), Windows behaviour, and folder totals speed on million-file scans. Windows CI's workspace tests failed on `0a202d2` before this work; the failing test is unknown because job logs need a GitHub login.

## 2026-11-21 · Windows CI lint repair

Windows CI had failed at Clippy since `7c4352d`, so its schema, package, test and build steps were skipped for three pushes. Two Windows-only lints were the cause: `chunks_exact(2)` in scan-store's Windows path decoding (now `as_chunks::<2>()`), and a needless `&format!` in the Windows Recycle Bin restore error. `.github/scripts/clippy-windows.sh` now reproduces the CI lint from macOS using placeholder C and resource compilers; Clippy does not link, so this checks Windows code paths without a Windows machine but proves nothing about Windows builds or behavior.

| Check (macOS 27.2, Rust 1.100.0) | Result |
| --- | --- |
| `sh .github/scripts/clippy-windows.sh` | Passed (was 2 errors) |
| `cargo fmt --all -- --check` | Passed |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | Passed |
| `cargo test --locked --workspace` | **98 passed**, 0 failed, 6 ignored |

**Pending:** a Windows CI run on the pushed fix, which will also run Windows tests and packaging for the first time since v0.2.

## 2026-11-18 · Five-layout website study

Added `design-lab/` as a separate, self-contained interactive website for later design review. Workbench starts from the user's preferred dense rox analysis pattern; Harbor, Atlas, Focus and Ledger change the layout structure as well as palette. The study reviewed local rox screenshots, GPUI's official showcase and Krokiet screenshot previews. Sources, tokens, tradeoffs and suggested native mappings are recorded in `design-lab/DESIGN.md`.

The website supports sample-file search/filter/sort, inspection, kept-copy selection, queue confirmation, simulated movement and restore, cancellable sample scans, layout comparison and locally saved favorites. It does not access the filesystem or alter the Rust desktop UI. `design-lab/dist/index.html` opens directly without a server or external dependencies.

**13 Node tests passed**: domain invariants, self-contained build, all five layout renderers and all 25 navigation combinations, confirmation/restore/reset events, cancellation and references/favorites. Tests execute templates/events with a minimal DOM boundary; this is not real browser acceptance. Preview socket binding was denied, the browser tool's profile was already in use, and a separate headless Chrome launch failed. Visual/mobile/keyboard/screen-reader acceptance remains pending.

Private Site registration succeeded, but source synchronization failed with DNS resolution for `git.chatgpt-team.site`. The Site identity is retained in the prototype's `.openai/hosting.json` for a future retry. No live deployment or screenshot is claimed. The usable deliverable is the portable HTML website in the repository.



## 2026-11-18 · v0.3 reviewed cleanup and recovery

Implemented the full v0.3 feature scope in the 0.3.0 development build: persistent Cleanup Queue and paged Recovery History, selected kept copies for exact duplicates, separate move/restore confirmations, current-exclusion checks, fresh native identity/version/hash and byte validation, native macOS Trash and Windows Recycle Bin adapters, no-overwrite restore, cancellation and per-item outcomes. Scans remain read-only. Protected locations, linked paths, hard links and detected cloud placeholders are blocked. Known protected browser caches remain ineligible.

A separate `cleanup-engine` crate owns filesystem evidence and native adapters without GPUI/SQLite. The desktop coordinates background work; scan-store owns migration 006 and the durable state machine. OS locking serializes cleanup across processes; synchronous FULL persists intent before native actions and receipts before verification. Interrupted moving/restoring items become Needs inspection and never retry automatically. Recovery records outlive scan removal. Read-only reconciliation verifies a manually restored original before releasing kept-copy reservations. SQLite write failures stop filesystem actions or stop further batch work as appropriate.

Logical size, potential allocated-size upper bounds, zero expected immediate release and observed volume available-space deltas are distinct. Shared allocation, snapshots, sparse/compressed files and cloud storage remain uncertain; there is no permanent deletion or empty-Trash operation. Folder picker, scans and exclusion edits cannot overlap mutation controls in one workspace. See [the recovery contract](cleanup-recovery.md) for race and durability limits.

Verified on **macOS 27.2 / Apple Silicon, Rust 1.100.0**:

| Check | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `cargo test --locked --workspace` | **98 passed**, 0 failed; 6 ignored (5 opt-in benchmarks and 1 native Trash test) |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | Passed |
| `cargo build --locked -p storage-clinic` | Passed |
| `python3 -B crates/scan-store/tests/test_schema.py` | **8 passed**, including v5→v6 history preservation and cleanup constraints |
| `python3 -B .github/scripts/test_package.py` | **14 passed** |
| Release build and macOS ZIP generation | Passed; `target/packages/Storage-Clinic-0.3.0-macos-arm64.zip` |
| Standalone archive verification, expected version 0.3.0 / macos-arm64 | Passed |
| Native macOS no-overwrite restore primitive, disposable directory | Passed, including direct native collision rejection and successful verified rename |
| Opt-in real macOS Trash round trip | **Attempted, blocked**: Foundation reported permission denied moving the generated fixture; no receipt or successful round trip |

The release toolchain still reports the existing `rust-objcopy` missing `@rpath/libLLVM.dylib` warning during debug-symbol stripping. Cargo returns success and the archive's payload, architecture, manifest and launch metadata verify. Signing/notarization and packaged launch remain unverified.

New tests cover persistence, distinct keeper reservations across trashed history, source/keeper changes, late folder entries, symlink replacement, read-only/hard-linked sources, sparse allocation evidence, exact confirmation membership, cancellation, partial native failure, missing/changed receipts, lock contention, abandoned intents, occupied restore destinations, exclusions added after queueing, malformed exclusion settings, and injected intent/receipt write failures. Ordinary pipeline tests use an injected adapter that moves only disposable fixture files; they do not establish OS Trash acceptance. No new benchmark result is claimed.

**Deferred native checks:** only the Apple Silicon Rust target is installed. Windows compilation, Windows 11 Recycle Bin/restore behavior, disabled/unavailable recycling, native crash/restart, mounted volumes and the complete GUI flow still require acceptance testing. The current tools do not provide working desktop capture; the previous failure was ScreenCaptureKit -3811. The platform checklist remains open in [tasks](tasks.md) and [release](release.md). The source implementation is complete; cross-platform release acceptance is not.

## 2026-11-17 · Curated read-only browser cache evidence

Implemented the initial app cache policy task for Google Chrome stable and Chromium HTTP caches. The engine matches only documented default native layouts under macOS `/Users/<account>/Library/Caches` or Windows drive-rooted `Users/<account>/AppData/Local`; custom roots, other browsers/channels, UNC paths, and sibling profile data are excluded. Known path literals are compared without converting account, profile, or filename identity to lossy text. Parent traversal is rejected. Policy sources and exact limits are recorded in [cache policies](cache-policies.md).

Review, Inspector, and CSV use the same existing cleanup-candidate API, with App caches appended to preserve earlier group identifiers. A cache match supplies explicit metadata-only evidence and Protected risk; no browser contents, process state, deletion, or reclaimable-space claims are involved. Empty-file precedence remains unchanged. Saved scans gain the classification through metadata queries without a schema migration or reopening source files.

On Apple Silicon/macOS 27.2, **78 Rust tests passed**, with five benchmark tests ignored by the normal invocation. New tests cover both platform layouts, rejected siblings and channels, absolute/native paths, parent traversal, non-UTF-8 names and empty-file precedence, and a reopened synthetic SQLite scan whose Review candidates and CSV agree. The added native-name assertions also passed individually. Rustfmt, strict Clippy, and debug/release builds passed. The rebuilt macOS ZIP passed the new archive verifier. The preceding **14 packaging** and **6 schema** checks remain applicable; no package or SQL implementation changed in this batch. The known local symbol-stripping warning remains.

Windows layout tests ran here, but Windows native path execution and real browser installations are unverified. Interactive acceptance remains blocked by the capture failure recorded below. No additional benchmark run or performance claim was made for these metadata rules. Broader application support needs separately curated evidence; reviewed cleanup/recovery and signed distribution remain future milestones, not completed work.

## 2026-11-17 · Package verification and CI artifacts

Development ZIPs now include a version/platform manifest and SHA-256 payload hashes. The packager validates the completed archive before atomic replacement. A standalone `verify_package.py` checks the exact file layout, duplicate entries, regular-file types, streaming hashes, native executable architecture, and macOS launch metadata/execute permissions without extracting or executing the app. Metadata reads and hash buffers are bounded. These integrity checks do not provide signing or publisher authentication.

Both native workflows now build and verify release ZIPs after their existing checks and upload artifacts named with the platform and source revision, retained for 14 days. The upload action is pinned to its official v4.6.2 commit. Workflow YAML parses locally; remote execution is still unverified. Shell access to GitHub failed DNS resolution, so no remote CI run is claimed.

Verified on Apple Silicon/macOS 27.2: **14 packaging tests** and **6 SQLite schema tests** passed. New package tests cover modified payloads, malformed/oversized manifests, duplicate/unexpected files, wrong architecture/version, invalid launch metadata even with a matching checksum, missing execute permission, symlinks, invalid ZIP data, and preservation of earlier artifacts on validation failure. The release build and standalone verification of `target/packages/Storage-Clinic-0.1.0-macos-arm64.zip` passed. The previously documented `rust-objcopy` missing-`libLLVM.dylib` stripping warning remains. The unchanged Rust application retains the preceding 74-test, Rustfmt, strict Clippy, and debug-build results; those checks and benchmarks were not repeated for Python/workflow-only changes.

Retried native testing through the extracted app bundle. Desktop automation failed with ScreenCaptureKit error -3811 (audio/video capture failure), so packaged launch and all current visual/keyboard checks remain unverified. Process inventory was also unavailable (`sysmond` service missing). No screenshots or demo were fabricated. Windows hardware/runtime, mounted volumes, real-photo calibration, accessibility, signed distribution, and later mutation/recovery work remain open as detailed in the task and release checklists.

## 2026-11-17 · UI state and evidence hardening

Source review found that Overview's last-scan card could navigate to a different previously opened history entry, CSV export accepted overlapping requests, and the Results age filter still clamped negative scan timestamps. Fixed the navigation target, added a Results-owned export busy flag across picker/write phases and scan switches, and routed age filtering through the shared saved timestamp with checked arithmetic and visible errors.

Review now preserves incomplete-analysis and skipped-check notices even when saved groups exist. Empty messages distinguish unavailable/incomplete analysis, partial indices, checked files/images with no groups, metadata candidates, and observed folders. A Refresh button reloads the current group page and its initial previews using the existing background tasks. Status rules and their tests live in `workspace/review/status.rs`.

Verified on Apple Silicon/macOS 27.2: **74 Rust tests passed** (five benchmarks ignored by the default invocation), Rustfmt, strict Clippy, and the debug build. New tests exercise age cutoffs through real SQLite queries at pre-epoch nanosecond boundaries, overflow rejection, and Review notices for incomplete groups, completed empty checks, and skipped/error counts. Existing CSV I/O tests still pass. No schema, dependency, or packaging-script changes were needed.

The release build passed, and the rebuilt macOS ZIP passed integrity, launch-metadata, executable-permission, and current-binary equality checks. The existing local `rust-objcopy` missing-`libLLVM.dylib` stripping warning remains. Native navigation, repeated-click export/picker behavior, Review Refresh, keyboard/accessibility, Windows, and mounted-volume checks remain untested; their exact scenarios are added to the release checklist. This pass is source-level UI hardening, not an interactive smoke test or accessibility certification. Benchmarks were not repeated because scanning and verification algorithms are unchanged.

## 2026-11-17 · Performance diagnostics and failure recovery

Added wall-clock diagnostics for setup, indexing, candidate queries, duplicate verification/writes, image analysis, commit, and the volume query, plus the largest same-size candidate set. Release benchmarks print them; ordinary runs can enable `RUST_LOG=storage_clinic=debug`. Timings do not claim device throughput or phase-specific CPU measurements.

The worker now stops accumulating image records if saving is unavailable and releases the queued records after an indexing write failure. Added synthetic regression tests for corrupted storage (preserve original bytes and retain a bounded preview), disappearing text/image files after indexing (preserve the full index and remaining valid groups), duplicate-group savepoint rollback, and failed scan finalization (preserve earlier history and discard uncommitted records).

Automated checks on Apple Silicon/macOS 27.2: **71 Rust tests passed**, five benchmarks ignored by the default suite. Rustfmt, strict Clippy, and debug/release app builds pass. No SQL or package-script change was made, so those suites were not repeated. The rebuilt unsigned macOS ZIP passed integrity, launch-metadata, executable-permission, and current-binary equality checks, separately from launch. The existing local `rust-objcopy` missing-`libLLVM.dylib` stripping warning remains.

Three separately executed release benchmark scenarios passed. Mostly unique 100,000-file scans took 3.61 / 3.62 s; duplicate-heavy scans took 7.76 / 7.93 s. File verification accounts for about 84% of the duplicate-heavy first scan, versus 82 ms for candidate queries. The new 20,000-file same-size candidate set found one 10,000-member duplicate group on all three passes (1.054 / 1.076 / 1.037 s, 26,800 KiB peak process RSS). See [phase measurements](benchmarks.md#phase-profiling-and-larger-candidate-sets--november-17-2026).

Earlier full-scan slowdowns did not reproduce; no normal-path performance fix is claimed. Current measurements cover warm synthetic inputs, not cold caches, device I/O, large photo libraries, or UI frame times. The finalization test injects a constraint failure, not real disk exhaustion. GUI/Windows/mounted-volume checks remain deferred. Next performance work should focus on file verification substeps or representative photo workloads, rather than changing SQLite indexes without evidence.

## 2026-11-16 · Grouped dashboard and inspection batch

Grouped the remaining work in [the task plan](tasks.md#grouped-implementation-batches), then implemented the read-only dashboard and inspection batch together:

- Overview loads the latest saved findings, extension-based storage categories, and up to five recent scans. Loading happens off GPUI at startup, on opening Overview, after a scan, and on Refresh. Loading/error/empty states are explicit; historical data is distinct from the session-only volume snapshot.
- Each row offers Open results, Review findings, and Scan again. Review actions select the same scan in Results. Scan again respects the existing active-scan and exclusion-settings guards. History remains available through All scan history.
- Summaries label cancelled indices as partial and distinguish unfinished duplicate/image analysis from finished checks with no groups. Counts of traversal issues and skipped analysis checks remain visible. Storage categories cover only the latest saved scan and represent logical bytes, including hard-linked names.
- File Inspector shows type and existing metadata-based cleanup evidence beside risk and duplicate evidence. Inspector, Review, and CSV now share a checked saved-time conversion, preserving pre-epoch milliseconds rather than clamping them. Unsaved previews explicitly lack cleanup evidence.

On Apple Silicon/macOS 27.2: **67 Rust tests passed**, four benchmark tests ignored by the normal suite; Rustfmt, strict Clippy, and the debug build passed. New tests cover empty history, reopening and bounding recent scans, category totals from the latest partial index, incomplete-analysis labels, history during an active write transaction, and saved timestamps on both sides of the epoch. Existing Review/export/scanner tests pass with the shared timestamp API.

No SQL, migration, dependency, or packaging-script changes were needed; schema/package test suites were not repeated. The release build passed and the rebuilt ZIP passed integrity, launch-metadata, executable-permission, and current-binary equality checks. The existing local `rust-objcopy` missing-`libLLVM.dylib` stripping warning remains. Interactive UI, keyboard/accessibility, Windows, and mounted-volume checks remain deferred. End-to-end performance benchmarks were not repeated, and no responsiveness measurements are claimed. Next engineering batch: isolate performance variation and exercise larger candidate/error-recovery workloads; signing and mutation/recovery remain separate work.

## 2026-11-16 · Overview volume-space snapshot

Implemented the next read-only dashboard task: Overview shows capacity and space available to the caller for the selected directory's volume after a scan. The engine owns native `statfs`/`statvfs` and `GetDiskFreeSpaceExW` adapters; GPUI only renders the worker's result. macOS uses 64-bit block counters to avoid the narrower Darwin `statvfs` representation. No dependency or schema change was needed.

The card identifies the scan root, labels the numbers as a snapshot, and explains quota/shared-storage limits. It does not estimate reclaimable space. Query failures preserve completed results; already-cancelled scans skip the query. Snapshots remain session-only rather than appearing as historical or live measurements. Native calls on unavailable/network volumes can still block their background worker until the OS returns.

Verified on Apple Silicon/macOS 27.2: **63 Rust tests passed**, four benchmark tests ignored by the normal suite; Rustfmt, strict Clippy, and the debug app build passed. New tests cover allocation arithmetic beyond 32-bit counts, overflow, full/invalid volumes, native Unicode directory paths, missing paths, regular files, symlinks, and preserving a completed scan after its selected directory disappears. Existing cancellation and storage-fallback tests now verify volume-query behavior. Windows-only tests cover UNC/extended paths and unpaired UTF-16 code units, but have not run here.

The release build and rebuilt macOS package passed; ZIP integrity, launch metadata, executable permissions, and equality with the release binary were verified separately from launch. The existing local `rust-objcopy` missing-`libLLVM.dylib` stripping warning remains. SQL and packaging code are unchanged, so their six-test suites were not repeated. End-to-end benchmarks were not rerun; earlier measurements do not include this query. Interactive checks remain deferred at the user's request. Native Windows queries, mounted volumes, quota behavior, and the new Overview card still need platform testing. Next dashboard work: saved findings/recent-scan presentation; cleanup and recovery remain outside this read-only release.

## 2026-11-16 · Small-file hashing and unsigned packages

- Duplicate candidates at most 16 KiB now reuse the sample's complete SHA-256 instead of reopening and hashing twice. Final byte comparison and file-version revalidation remain mandatory. A boundary regression covers empty files through 16 KiB + 1, including a changed middle byte outside the sample. Cache usage skips SQL writes when both counters are zero.
- `.github/scripts/package.py` builds a native release binary and creates an unsigned macOS application ZIP or Windows executable ZIP. It uses Cargo's artifact path, checks binary architecture, preserves an existing ZIP on failure, and cleans staging files. Six Python tests cover both layouts and validation/failure paths; both CI workflows now run them.
- Built `target/packages/Storage-Clinic-0.1.0-macos-arm64.zip` on Apple Silicon. Checked ZIP integrity, plist launch metadata, executable permissions, and embedded binary equality. The linked macOS libraries are system libraries/frameworks. This is archive validation, not a successful packaged launch.

Automated checks on macOS 27.2: **58 Rust tests passed**, **6 schema tests passed**, **6 packaging tests passed**, Rustfmt, strict Clippy, and debug/release app builds passed. Four benchmarks are ignored in the default suite. This follow-up separately ran the focused hashing benchmark and the duplicate-heavy integrated benchmark before and after the change; the other two integrated benchmarks were run in the preceding hardening pass. The local release build still reports the previously recorded missing-`libLLVM.dylib` symbol-stripping warning.

The focused hashing stage took 0.262 s with rereading versus 0.134 s with reuse over six alternating rounds of 1,000 files. Integrated timings varied substantially (11.70 / 9.70 s before, 17.75 / 16.15 s after); fixture creation also slowed, so the end-to-end regression is not considered resolved. See [measurements](benchmarks.md#small-file-follow-up--november-16-2026).

Deferred at the user's request: interactive app testing. Packaged launch, Windows native packaging/execution, mounted volumes, real-photo calibration, accessibility, signing, and notarization remain unverified or outstanding. The application stays read-only; cleanup and recovery remain future work.

## 2026-11-16 · Read-only completion and hardening

| Area | Implemented and verified |
| --- | --- |
| Empty folders | Scanner directory observations, migration v4, paged Review view, and CSV directory rows. Fixtures cover hidden/excluded contents, unreadable folders, symlinks, cancellation, partial/reopened scans, and separation from file totals. |
| Risk evidence | Protected/high/unknown review-only tiers in Review, Inspector, and CSV. Rules conservatively flag known system, app, cloud-managed, personal, and development paths. They are not complete OS/cloud-provider detection. |
| Incremental hashes | Migration v5 caches full SHA-256 hashes for candidates at least 64 KiB. Native identity, size, modification/creation/change times and algorithm must match; every duplicate still undergoes byte comparison. Tests cover restored timestamps, replacement, hard links, collisions, rollback, and reopening. |
| Reader availability | WAL allows completed history and file pages to remain readable while a 10,000-row scan holds a write transaction. This regression test failed under the old journal mode and passes with WAL. A second writer still gets a clear contention error. |
| Bounded images and review | At most two decode workers; encoded-size, dimension, and decoder-allocation limits; cancellation-aware reads; shared native version checks. Review retains at most 200 members/candidates per group and supplies 320×220 PNG thumbnails instead of full-resolution file paths. Preview errors remain visible. |
| Export and dates | Streaming CSV with risk and entry-kind evidence, unique temporary files, atomic replacement, scan-tree/app-data guards, and formula defusing. Tested failed exports, existing neighbors, Unicode names, symlink parents, and database protection. Date filters and sorting preserve nanoseconds and put unknown dates last. |
| Maintainability | GPUI scheduling stays in `scan.rs`; blocking pipeline and integrated tests live in `scan/job.rs`. Shared file-version checks now serve duplicates, images, and previews. Cache storage remains in the store crate. No new dependency was introduced. |
| Automation | Added macOS Apple Silicon CI and expanded Windows CI with rustfmt, strict Clippy, and schema tests. These workflow changes have not been run on GitHub in this session. |

### Automated checks on Apple Silicon, macOS 27.2

- `cargo fmt --all -- --check`: passed.
- `cargo test --locked --workspace`: **57 passed**, zero failures; three benchmarks intentionally ignored by the default test invocation.
- `cargo clippy --locked --workspace --all-targets -- -D warnings`: passed.
- `cargo build --locked -p storage-clinic`: passed.
- `cargo build --locked --release -p storage-clinic`: passed; the same local symbol-stripping warning occurred. The release executable is `target/release/storage-clinic`.
- `python3 -B crates/scan-store/tests/test_schema.py`: **6 passed**.
- `cargo test --locked --release -p storage-clinic --no-run`: built successfully, with a local `rust-objcopy` missing-`libLLVM.dylib` stripping warning.

### Benchmarks, separately executed

All three ignored release benchmarks passed individually. Final 100,000-file totals: mostly unique 4.15 s first / 3.87 s repeat; duplicate-heavy 12.33 s first / 16.32 s repeat; peak process RSS approximately 17.3 MiB. Cancellation including commit returned within 85 ms in these runs. The eight-file, 256 MiB duplicate fixture improved from 0.167 s to 0.035 s with eight revalidated cache hits. See [benchmark methodology, CPU time, and limitations](benchmarks.md#integrated-hardening-pass--november-16-2026). Small-file timings are slower than the earlier recorded baseline; no broad speedup is claimed.

### Interactive and platform checks not completed

Desktop automation could not select the unbundled executable, and the Mac was locked. A direct development launch reached GPUI but failed in macOS pasteboard initialization (`NSPasteboard generalPasteboard` returned NULL). This is a blocked interactive test, not a passed launch or evidence that the new views work visually. No screenshots or demo were captured.

Skipped in this pass: Windows execution/Windows 11 UI smoke, mounted-volume selection, current macOS UI smoke, real-photo threshold calibration, full accessibility audit, cold-cache/device-I/O measurements, and signed distribution. Native invalid-UTF-8 destination creation was not supported in this Mac session; the filesystem export test uses Unicode here and reserves invalid-byte filenames for Linux. Native path serialization remains covered separately.

The v0.3 mutation/recovery features and v1.0 distribution work are **not implemented** by this pass. The application remains read-only as required by the current release scope. Named profiles and deeper archive/customization work remain conditional on user evidence.

## 2026-11-15

| Status | Work |
| --- | --- |
| Completed | Read the full product specification, assessed this Mac, reviewed the local Rox and Czkawka clones, and checked GPUI Kit's pinned runtime, setup, and component APIs. |
| Verified on Apple Silicon | Built the locked GPUI Kit app using Rust 1.100.0 and Xcode Command Line Tools. The workspace tests cover traversal, filesystem permissions, exclusions, symlinks, hard-link accounting, cancellation and largest-file selection. |
| Implemented in source | Native folder picker, read-only background scan, live progress and cancellation, a 100-file preview sorted by size, 1 GiB large-file findings and metadata in File Inspector. Example results are available before the first scan. |
| macOS smoke check passed | The user launched the app from Terminal and confirmed that the native picker scanned the selected folder. |
| SQLite persistence verified | Cached and built bundled `rusqlite`. The workspace tests reopen a database, search for a file outside the preview, recover cancelled scan metadata, and confirm rollback when a writer is dropped. |
| Results and History views implemented | The virtualized table presents up to 100 rows per page. Search covers every indexed file in a saved scan. Scan History opens past scans, including cancelled ones. An unsaved scan shows an error and a temporary preview. |
| Scan History smoke check passed | The user confirmed the saved scan reopened after restarting the macOS app. The History sidebar now uses GPUI Kit’s bundled calendar icon to resolve the reported missing SVG. |
| Scan exclusions and exact duplicates | Added persistent path exclusions, staged SHA-256 and byte comparison, migration of existing history, and duplicate evidence in Scan Results and File Inspector. The Apple Silicon build, strict Clippy, 30 Rust tests, and 4 SQLite schema tests passed. |
| Traversal benchmark | The release scan engine averaged 267,804 files/s with 2,272 KiB peak worker RSS and 6.5 µs median cancellation latency on the synthetic 100,000-file fixture. See [method and results](benchmarks.md). |
| Windows CI ready | Added a Windows x64 MSVC workflow that builds the desktop executable and runs the workspace tests. Native Windows execution is pending. |
| File-type breakdown | Saved scans show counts and logical bytes per type, from file extensions, with an Other fallback. Totals load off the UI thread and cover partial and reopened scans. On Apple Silicon, rustfmt, strict Clippy, 32 Rust tests, and the app build passed. Not yet checked in the running app. |
| Smoke fixture | Added `cargo run --locked --release -p scan-engine --example smoke_fixture -- <new folder>`. It writes 120,023 readable files: 120,000 searchable `report-*` files in six types, small duplicate and same-size groups, six sparse 2 GiB identical `.dmg` files for large-file findings and cancellable verification, an `exclude-me` folder, and an unreadable `locked` folder on Unix. Generated on macOS in 6.6 s, 60 KiB on disk. Run `chmod 755 <folder>/locked` before deleting it. |
| macOS smoke, first findings | The user scanned the smoke fixture: 120,023 files, 18.7 GiB logical size, 6 large files, and the expected permission error for `locked`. A second app instance then reported `database is locked` because each scan holds the write lock until it finishes. The message now explains that another window is saving a scan. Duplicate checks looked stalled in `cargo run`: debug SHA-256 verified 2 GiB at 119 MiB/s. Building `sha2` at opt-level 3 in dev raised it to 1,426 MiB/s (release 1,691 MiB/s). Rustfmt, strict Clippy, 33 Rust tests, and the app build passed. Closing the window left the process running, so relaunches added instances; the app now quits when its window closes. Automation could not click the close button (no assistive access), so that fix awaits a manual check. The rest of the smoke checklist is still pending. |
| macOS smoke test passed | The user ran the debug build on Apple Silicon against the smoke fixture. Confirmed: 120,023 files, 6 large files, the `locked` permission error, 5 verified duplicate groups (including the 10 identical `exclude-me` files), file-type totals summing to every file, paged search for `report-099`, Inspector duplicate evidence with mouse and keyboard, Duplicates only, cancellation during traversal and duplicate verification, folder exclusion, scan history after restart, and quit on window close. Mounted-volume selection was not exercised. |
| Windows x64 CI passed | GitHub Actions run 43706980591 on `windows-2022` passed the locked workspace tests and built `storage-clinic` for `x86_64-pc-windows-msvc` at commit a301c09. The Windows 11 desktop smoke test is still pending. |
| End-to-end benchmark | The release pipeline scanned and saved 100,000 files in 3.2 s for mostly unique files and 8.1 s for the duplicate-heavy input, with 2,000 verified groups. Peak process RSS was about 16.5 MiB, review queries took under 47 ms, and cancellation returned within 14 ms. See [benchmarks](benchmarks.md#end-to-end-benchmark). Cold-cache timing and frame-level responsiveness were not measured. |
| Image similarity evaluated | On 16 synthetic scenes with 12 edits each, a 64-bit difference hash at distance ≤ 6 matched 122 of 160 in-scope copies with no false matches across 20,280 pairs from different scenes. It matched every resize, brightness, contrast, JPEG, and watermark copy, but no crops of 15% or more. See [image similarity](image-similarity.md). The threshold still needs confirming on real photos. |
| Review views implemented | Scans now hash supported images on every core after duplicate verification and save similar-image groups through migration v3. A new Review page lists exact and similar groups in separate tabs with side-by-side previews and evidence. On Apple Silicon, rustfmt, strict Clippy, 37 Rust tests, 5 schema tests, and the app build passed. On the updated smoke fixture's `images/` folder, the engine found the three sunrise variants and the sunset pair, and counted one unreadable image. The Review page has not been checked interactively. |
| Cleanup candidates implemented | The engine matches saved file metadata against six review-only rules and explains each match. Review has a Cleanup candidates tab that groups them by rule and shows up to 200 cards per group. The smoke fixture now includes a temporary file, an Office lock file, an incomplete download, and old and recent files in `Downloads`. On Apple Silicon, rustfmt, strict Clippy, 39 Rust tests, the schema tests, and the app build passed. The tab has not been checked interactively, and empty folders are not detected yet. |
| Export, Scan again, filters, and sorting | Scan Results exports a saved scan to CSV, filters by type and age, and sorts five ways. Scan History repeats a scan. A security review found that leading whitespace could slip a formula past the CSV guard, so that was fixed. Adding sort expressions first slowed the first page from 0.2 ms to 55 ms. Constant ORDER BY clauses restored it: 0.2 ms first page, 31.5 ms last page, and about 46 ms search on 100,000 files. On Apple Silicon, rustfmt, strict Clippy, 41 Rust tests, the schema tests, and the app build passed. Not yet checked interactively. |
| Remaining interactive checks | Select a mounted volume through the picker on macOS. Build and run the desktop workflow on Windows 11 x64. |
| Release downloads | Added a tag-triggered release workflow: macOS arm64 DMG + ZIP, Windows x64 and ARM64 `.exe`. The DMG step ran locally on Apple Silicon (12 MB image with the app and an Applications link). Windows release builds now use the GUI subsystem. Neither Windows `.exe` has been launched on Windows yet; ARM64 is cross-compiled and unrun. |
| Check for updates | A click-only check in both themes reads where GitHub's `releases/latest` redirects and offers the newer release page. The real request returned `v0.4.1`; rustfmt, strict Clippy and 116 workspace tests passed, and the UI smoke screenshots show the button in both layouts. The check has not run on Windows, and the "Get" state is only covered by the version-comparison test until a newer release exists. |

## Next development session

Use [the release checklist](release.md). Run the integrated desktop on an unlocked Mac, then the updated Windows CI and Windows 11 smoke test. Check all four Review tabs, thumbnail failures, empty-folder paging, filters, Scan again, and CSV. Confirm a mounted volume and the similarity threshold on real photos. Investigate the slower duplicate-heavy benchmark before claiming performance improvements. Capture screenshots/demo only after actual interactive verification. Keep destructive cleanup and signed distribution as the later milestones recorded in [tasks](tasks.md).
