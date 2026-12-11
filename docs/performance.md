# Performance

## Rune desktop, 11 December 2026

On an Apple Silicon MacBook Air the signed-in 0.3.2 release showed 72.9 MiB
physical footprint in `vmmap -summary` with a 134.0 MiB peak. Four samples
from `top -l 4 -s 1` reported 0.0%, 0.0%, 0.1% and 0.0% CPU. This is a
short idle sample. Cached content, push and window activity affect results.

The 0.3.2 release build used Rust 1.99.1, LTO disabled and 16 codegen units.
The probe uses a 1240 × 800 Rune runtime at 2× scale, warms up for 40
frames and alternates scroll direction every 160 frames. A single run gave
the following wall times for wheel handling, layout, text and scene generation.

| Messages | Frames that moved | Median | p95 | p99 |
|---|---|---|---|---|
| 10,000 | 600/600 | 0.154 ms | 0.471 ms | 0.558 ms |
| 100,000 | 600/600 | 0.151 ms | 0.445 ms | 0.476 ms |

These timings exclude presentation, GPU submission, network and frame pacing.
They cannot establish display FPS. The probe differs from the earlier egui
benchmark. To repeat the current measurement, run

```sh
cargo run --locked --release --example perf_probe -- 10000
cargo run --locked --release --example perf_probe -- 100000
```

## Historical measurements for 0.1 and 0.2

The remaining sections describe the earlier egui client.

## Workspace redesign, 11 December 2026

On an M3 MacBook Air running macOS 27.0.1, the 0.2 release build spent
about half as long in UI work during the scroll workload. Both builds used
Rust 1.99.1 and the same offline fixtures. Each cell below is the median of
five alternating runs of 600 headless frames at 1280 × 800. The p95 column
uses the 95th percentile from each run. These times exclude GPU presentation,
network activity and frame pacing.

| UI work per frame | 0.1 median | 0.2 median | 0.1 p95 | 0.2 p95 |
|---|---:|---:|---:|---:|
| Scroll, 5,000 messages | 0.279 ms | 0.127 ms | 0.299 ms | 0.136 ms |
| History, 100,000 messages | 0.181 ms | 0.093 ms | 0.234 ms | 0.101 ms |

The native Retina idle fixture settled at 0.0% CPU for the last three
one-second samples in both builds. A single physical footprint sample from
`vmmap -summary` was 121.1 MiB before and 125.4 MiB after. Earlier samples
varied with window activity. These short runs do not establish a memory
saving or predict signed-in usage. See the [samples](performance-data/workspace-0.2.json).
In separate 13-second native scroll runs with 5,000 messages, the fixture
recorded 635 paint callbacks before and 663 after (48.8 and 50.9 per second).
Those callbacks count rendering work, not frames presented by the display.
The new build used 11.9–18.0% of one core in three one-second scroll samples
and 186 MiB at the memory sample. Window visibility and other desktop activity
affect the native fixture. The headless comparison isolates UI work.

The baseline was `a4ebc91`. Reproduce the headless runs with the commands
below, using `--frames 600` and either `--case history --messages 100000` or
`--case scroll --messages 5000`.

## Earlier measurements

The following data covers offline fixtures on 15 October 2026 and a
signed-in session after restart on 16 October. See the
[raw results](performance-data/latest.json) for source revisions and samples.

## Native release builds on macOS

Both machines have 16 GiB RAM and macOS 27.0.1. The M4 Mac mini uses a 1× display;
the M3 MacBook Air uses a 2× Retina display. Memory is physical footprint in MiB.

| Workload | Mac mini | MacBook Air |
|---|---:|---:|
| Ordinary app, offline demo, settled | 57 MiB | Not measured |
| Signed-in app after restart, 16 October | Not measured | 130 MiB |
| Performance fixture, idle | 57 MiB | 122 MiB |
| Fixture after 20 full HD image previews, viewer closed | 88 MiB | 161 MiB |
| Fixture after 100 full HD image previews | 92 MiB | Not measured |
| Fixture after five 4K image previews | 159 MiB | Not measured |
| Settled idle CPU | 0.0% | 0.0% |

The ordinary executable includes the tray/window shell; the fixture does not.
The signed-in Air session used 130 MiB after restart, with four idle CPU samples
at 0.0%. These short measurements do not establish a long-session footprint.

On the Air, holding a message-loading indicator used 0.0% GPU active time in an
eight-second Instruments trace window. This is active time for the fixture
process, not Activity Monitor's `% GPU`. On the Mini, a 5,000-message scroll
workload used 22.55% of one CPU core.
Settled windows return to sleep. Loading indicators are static, and native
frames have a ceiling at the monitor refresh rate if OpenGL vsync does not block.

## Memory policy

| Storage | Policy |
|---|---|
| Compressed display-image sources | 16 MiB shared RAM budget |
| Thumbnail textures | 16 MiB RAM/GPU texture budget; current visible working set can exceed it |
| Original preview texture | Released on the first pass without the viewer |
| Decoded image pixels | One worker; released after texture upload; 128 MiB decoder allocation limit |
| Graph-hosted encoded downloads | 128 MiB SQLite payload budget per account, least recently used |
| Inactive histories | At most 12 conversations total and 2,000 inactive messages including replies |
| Draft and pending/failed-send images | Authoritative PNGs retained independently of the display cache |
| Script fonts | Loaded by a worker when visible text needs them; then retained |

The active conversation is preserved. Conversations with unsent messages or
replies can exceed the history limits. Evicted histories reopen from SQLite
without forcing a Graph fetch. SQLite metadata, reusable pages and WAL data
are outside the encoded-download budget.

These limits do not cap the whole process. Retina window surfaces, the font
atlas, decoder temporaries, protected drafts and driver/allocator allocations
also consume memory. The five-4K-image run peaked at 317 MiB despite settling
at 159 MiB with only 2.27 MiB in the texture loaders. Once script fonts were
needed, the Mini's Unicode fixture used 135 MiB rather than the Latin demo's
57 MiB. CJK and Arabic glyph availability was verified on both Macs.

## History layout

Release-mode headless frames over 100,000 messages take about 0.10 ms median
and 0.11 ms p95 on the M4.
Only nearby rows are laid out. A cached prefix-sum index finds those rows and
updates their measured heights without walking the full history every frame.
New histories and width/font changes still require an initial index rebuild.
These timings exclude tessellation, GPU rendering, networking and frame pacing.
Tests run the same views without a display or account.

## Measuring the legacy client

```sh
export CARGO_TARGET_DIR="$PWD/target"
cargo build --manifest-path legacy/Cargo.toml --locked --release --bin wren --example perf_probe
CODESIGN_IDENTITY=- \
packaging/macos/bundle.sh target/release/wren target/Wren.app 0.1.0
open -W -n --stdout /tmp/wren-startup.txt target/Wren.app --args --demo --measure-startup
open -n target/Wren.app --args --demo
# After settling, inspect this bundle's PID with footprint, vmmap and top.

cargo run --manifest-path legacy/Cargo.toml --locked --release --example perf_probe -- \
  --case history --messages 100000 --frames 300 --output history.jsonl
```

The reproducible Inter configuration is the default for headless comparisons.
Use `--system-fonts` for normal platform fonts. For native fixtures, bundle
`target/release/examples/perf_probe` in a separate app and launch it with
`open` and `--native --system-fonts`.
Launching a bare executable over SSH can add several seconds of LaunchServices
startup delay. In the app, ⌘⇧P shows frame CPU time, frame count and time to the
first UI frame.

Microsoft Teams was not measured side by side. Comparing clients requires
summing every helper process and matching window size, scale, account and view.
