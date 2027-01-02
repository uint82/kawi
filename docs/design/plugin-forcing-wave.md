# Plugin API forcing wave

Status: accepted plan for the first plugin-API proof and the first track in
`docs/design/rust-sdk-roadmap.md`. Contract changes remain Experimental and
follow `plugin-contract.md`. No plugin-specific host function and no redesign
of the edit, undo, or event-loop core are in scope. If a slice needs either,
stop and write an architecture proposal. Freeze a component at 1.0 and start
the old-binaries-must-keep-loading CI gate from then on.

Existing baseline: the external `markers` plugin (v0.4.0 at
`../kawi-markers-plugin/`, separate repo, published SDK 0.15.0) is a
real-plugin latency and memory regression baseline only. It does not satisfy
the outside-author requirement: it was written with knowledge of the host, and
its release flow only proves a plugin can build and ship against the published
SDK. Keep the repo out of this workspace and rebuild its source against each
new Experimental contract instead of expecting v0.4.0 binaries to keep loading.

Order:

1. Fuzzy finder, building the test harness along with it.
2. Surround.
3. Git gutter.
4. Go/no-go once the gates below pass.
5. Finish R3: template test, error message pass, and authoring docs.
6. Formatter, fuzzy finder live grep and replace, task panel, and
   representative Neovim-style plugin port probes, as needed
   (`docs/design/plugin-port-probes.md`).
7. Have someone else write a plugin from the docs alone.
8. Release API 1.0.

Steps 5 onward assume a go. If it is a no-go, fix what failed first.

## Slices

- **Fuzzy finder.** Stream a file list from a process job, filter it per key in
  an overlay, cancel stale work, and open the selected path. First consumer of
  the harness, which covers scripted host replies, events or callbacks, denial,
  and no-effect assertions.
- **Surround.** Add or replace delimiters from normal and visual selections as
  one revision-checked edit, then restore cursor and selection. Exercises
  keymaps, commands, and target selection.
- **Git gutter.** Read the index with read-only Git plumbing, diff it against
  the unsaved buffer asynchronously, debounce buffer and save events, cancel
  old jobs, and set or clear signs per buffer revision. Covers non-repos,
  untracked files, and close cleanup.

## Gates

All gates pass on the release build on the machine below. Run each three times
and use the worst run; never relax a limit using a baseline. Keypress latency is
the plugin-added p99 from keypress to visible commit over at least 1,000 scripted
keys, with and without the plugin.

- All three slices work in real Kawi and their tests pass.
- The three new plugins add under 5 ms to keypress latency at p99.
- Fuzzy finder: first results from 100k files appear within 100 ms on a warm
  cache, from command or keypress to first rendered result after one warm-up.
- Stale search cancels within 50 ms and no stale result is shown or accepted.
- Peak plugin memory, guest plus host accounting, stays under 64 MB per plugin.
- Measure the rebuilt `markers` baseline on the same latency and memory
  workloads to catch regressions, keeping the same absolute limits.
- Permission, limit, and denial tests pass for every new capability, with no
  mutation on denial.
- On every Experimental contract change, rebuild the `markers` source against
  the new contract and check its behavior, and test that the old v0.4.0 binary
  is rejected with a clear error. This is regression testing, not a promise
  that Experimental binaries keep loading.

### Verified markers baseline gate results

Recorded on 2026-12-31 at commit `88f120da` on the
[forcing-wave test machine](#test-machine-and-files), with normal desktop
processes running. The rebuilt `markers` source ran three times with 1,000
samples per workload and run:

```sh
cargo test --release -p kawi --test fuzzy_gate markers_gate_meets_forcing_wave_limits -- --ignored --nocapture --test-threads=1
```

All limits passed on the worst run. Worst values are selected independently
per metric, so a plugin reference and its baseline reference can come from
different runs.

| Metric | Worst of 3 | Limit |
| --- | ---: | ---: |
| Editing plugin p99 | 2.648 ms | reference |
| Editing baseline p99 | 2.519 ms | reference |
| Added editing p99 | 0.130 ms | <= 5 ms |
| Large-buffer plugin p99 | 3.390 ms | reference |
| Large-buffer baseline p99 | 2.770 ms | reference |
| Added large-buffer p99 | 0.656 ms | <= 5 ms |
| Peak plugin memory | 2.19 MiB (2,293,760 bytes) | < 64 MiB |

The peak memory total was 2,293,760 guest bytes with no job, event, or overlay
bytes. The behavior check also passed against the rebuilt source, and
`cargo test -p kawi-plugin --features wasm rejects_the_released_markers_binary_with_its_contract_version`
confirmed the released v0.4.0 binary is rejected with its 0.15.0 contract
version.

## Test machine and files

- Machine: AMD Ryzen 3 7320U, 8 threads, 7 GiB RAM, Linux 7.2.14-arch1-1, Rust
  1.100.0, tmpfs work directory, otherwise idle.
- Corpus: deterministic 100,000 regular files under `/tmp/kawi-fuzzy-100k` on
  tmpfs, with nested paths and varied name lengths. Not committed.
- Plugins: `examples/plugins/fuzzy-finder/`, `examples/plugins/surround/`, and
  `examples/plugins/git-gutter/`, each a crate outside the default root
  workspace with its own tests.
- Baseline: `../kawi-markers-plugin/` stays external and is not vendored.
  Rebuild its source in a temporary build against each current Experimental
  contract for behavior, latency, and memory checks. Keep the released v0.4.0
  binary only as a negative fixture proving an incompatible old binary is
  rejected clearly. No old-binary compatibility gate exists before 1.0; freeze
  a 1.0 component at release and start that CI gate then.
- Tests: fixture components under `crates/kawi-plugin/tests/fixtures/wasm/`.
  Reuse `crates/kawi-plugin/tests/conformance/` and
  `crates/kawi/src/app/plugin/tests/` before adding machinery. Build the
  harness with the fuzzy finder; extract a shared helper only for a second
  consumer.

## Rough contract map

| Slice | Existing WIT surface | Friction to test |
| --- | --- | --- |
| Fuzzy finder | `editor-commands`, `editor-keymaps`, `ui-overlay` open/update/wait/close, `process-jobs` open/stream/kill, `editor-buffers-write.open`, `editor-windows.focus` | `ui-picker` is static, so live filtering needs the overlay loop. No file-walk API exists; enumerate through a job and cancel on each query change. |
| Surround | normal/visual `editor-keymaps`, `editor-commands`, `editor-read`, `editor-write.apply-edit`, `editor-control` | Keymaps bind complete chords to commands; there is no pending-key-sequence or text-object hook. Prove commands can capture target and delimiter, or stop if this needs a core change. |
| Git gutter | `editor-autocmds`, `editor-buffers`, `editor-schedule`, `process-jobs`, `editor-read`, `editor-signs.set`, `editor-decorations` | Async index-blob diff, debounce, revision-checked sign updates, and cleanup on close or missing repo. Watch stale results and diff size. |
| Markers baseline | `editor-read`, `editor-decorations`, `editor-signs`, `ui-message`, `ui-statusline`, `config-read`, activation events and autocmds | Rebuilt-per-contract behavior and latency/memory regression baseline. Use v0.4.0 only to check clear rejection of incompatible binaries; outside-author compatibility stays open. |

## Threat notes

- Fuzzy finder: control bytes or oversized lines in filenames or output,
  unbounded list memory, process scope and cwd, stale results after query change
  or close, path escape on open, overlay focus or paste capture.
- Surround: wrong buffer or revision, invalid or overlapping UTF-8 ranges, undo
  grouping, keymap conflicts, swallowed target keys, partial edits on denial.
- Git gutter: untrusted git output, unbounded diffs, late jobs after edit, save,
  or close, process cleanup on reload, leftover signs, repository or path scope.
- Markers baseline: keep the external repo out of this workspace and never
  vendor or patch it to hide a host gap. Rebuild it against each current
  contract for regression checks, reject old v0.4.0 binaries clearly, and start
  the frozen-old-binary compatibility gate only from a 1.0 component.
- Cross-cutting: least privilege and resource limits from the start. Bound
  queues, output, and memory. Denials make no state change. Each contract change
  needs a `.wit` edit, denial test, and short note; keep Experimental versioning
  and compatibility rules intact.
