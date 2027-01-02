# Plugin port probes

Status: Accepted, 2027-01-01. Width proof feeding R8 of
`docs/design/rust-sdk-roadmap.md`. Amended 2027-01-02: R6 uses the fuzzy-finder
search expansion as the next probe and starts UI primitive triage. It changes
no WIT, SDK, or runtime behavior.

## Context and Problem Statement

The forcing wave proved fuzzy finder, surround, and git gutter with headless
tests, real-editor use, and performance gates. Formatter, the fuzzy-finder
search expansion, and task panel are the next planned stress plugins. Those
workflows still do not show whether common Neovim-style plugins can be built
on the contract without plugin-specific host APIs.

The contract should grow from real ports, not guesses. A port that needs a new
primitive, an expensive composition, or too much memory gives concrete evidence
for primitive triage and the width review. Performance is part of that
evidence: a primitive that only works for small inputs does not prove the API
is usable.

A port is a plugin reimplemented in Rust against the WASM SDK and Kawi
contract. It is not a Neovim Lua runtime or compatibility layer; that runtime
remains dropped.

## Goals

- Port representative Neovim-style plugins one at a time until the selected set
  covers the primitive areas needed by common plugin workflows.
- Add the smallest general host primitive only when a named port workflow is
  blocked or stays over budget after composition.
- Measure each port and new primitive against explicit baselines and the
  forcing-wave performance rules.
- Log every blocker, workaround, and rejected request in the roadmap findings
  log.
- Feed the port and performance evidence into primitive triage and the R8
  width review.

## Non-goals

- Running unmodified Neovim Lua plugins, Vimscript, or a compatibility shim.
- Full feature parity with specific plugins or every plugin in the Neovim
  ecosystem.
- Plugin-specific host functions, speculative APIs, or API batches.
- Maintaining ports as Kawi products; they are development probes.
- Replacing the planned R4, R6, and R7 stress plugins.
- Defining exact WIT, SDK, or runtime changes in this document.

## Port selection

R4 formatter, R6 fuzzy finder live grep and replace, and R7 task panel are the
first probes. Add more ports in R8 where they cover workflows those three do
not.

Use the findings log and the roadmap's [candidate UI
primitives](rust-sdk-roadmap.md#candidate-ui-primitives) as the coverage map.
Select a real plugin when:

- its core workflows differ from existing probes;
- it exercises a suspected or known contract gap without requiring
  plugin-specific host behavior;
- it has a realistic workload for performance measurement;
- it can be scoped to core workflows without imitating unrelated features.

Record each selected port's source plugin, core workflows, primitive areas, and
performance workloads in this document before starting. Change the list only
when evidence shows a gap or overlap.

A port is complete when its core workflows run in real Kawi, its headless tests
pass, its performance gates pass, and every blocker is logged. A port that
cannot be completed still supplies evidence: the exact blocked workflow, the
attempted composition, any workaround, and the smallest missing primitive.

Do not start a port to promote an API already recorded as Deferred. Promote a
deferred finding when it blocks a named workflow or the same workaround appears
in a second port, as required by the roadmap.

## Delivery loop

For each port:

1. Implement the core workflows against the current contract. Use the headless
   harness (`plugin-test-harness.md`) for behavior; run the port in real Kawi
   for integration.
2. Record performance baselines before changing a host API.
3. Try existing methods first. When blocked, add one finding to the roadmap
   findings log with the plugin, workflow, failed composition, severity, and
   smallest general primitive that would unblock it.
4. If R8 accepts the primitive, implement it in a deliberate contract revision
   with the existing capability, scope, metadata, SDK, conformance, denial,
   limit, docs, and fixture requirements. Add one primitive per PR.
5. Rebuild and rerun the port's behavior tests and performance gates. A change
   that regresses another port or a forcing-wave plugin is not done.
6. Finish once no unlogged blocker remains.

A host API named after one plugin, or a port that branches on host internals to
hide a gap, does not count as a port.

## Performance evidence

The forcing-wave gates and test setup in `plugin-forcing-wave.md` remain the
acceptance limits and release procedure. Ports follow that protocol: release
build, named test machine, warm-up, and worst of three runs. A limit is never
relaxed to match a baseline.

### Baselines

Measure three separate comparisons:

| Baseline | Compare | Catches |
| --- | --- | --- |
| Host | Same workload with the plugin disabled and the markers baseline | Host changes that slow plugins or the editor |
| Port | Port enabled and disabled | Plugin cost added to input, updates, startup, and cleanup |
| Primitive | New API against the best existing composition, or a no-op path when none exists | Boundary, copy, layout, and other API overhead |

Record the composition each primitive replaces. A primitive that replaces a
workable composition must not make the measured workflow slower. If the
composition meets its budget, performance alone does not justify the API.

### Workloads and metrics

Use realistic data sizes and distributions, plus inputs near contract limits.
For every port and affected primitive, record:

- input latency, with p50, p95, p99, and worst run added by the plugin over at
  least 1,000 scripted keys;
- interactive waits: time to first result, visible frame or update, and stale
  work cancellation;
- activation and startup cost, including the first visible action;
- throughput for streams and refreshes such as search results, diagnostics, or
  job output;
- peak plugin memory including guest, host accounting, jobs, queues, and UI
  payloads, plus steady state and repeated open/close/reload cycles;
- primitive boundary cost: bytes copied or serialized, allocations, host calls,
  and scaling at representative, 10x, and near-limit payloads;
- failure and cleanup paths: denied calls, over-limit input, timeout, trap,
  cancellation, and repeated lifecycle operations.

Contract limits are test inputs, not assumptions. Test the exact limit and
beyond it. Failure paths must stay bounded and leave no queued work or retained
memory.

When a gate fails, use a resource checklist such as the USE method (CPU,
memory, and I/O utilization, saturation, and errors) to locate the bottleneck.
A profile explains a failure; it does not replace the user-visible gate.

### Measurement rules

- Gate on realistic workflows. Microbenchmarks measure a primitive's boundary
  cost; they do not prove end-to-end editor performance.
- Compare only results from the same hardware, OS, build flags, workload,
  cache state, and plugin revision. Record environment, commit, command, sample
  count, and per-run results with the gate result.
- Report tails, not only averages. A mean hides the slow frames users notice.
- Run baseline and candidate in the same session or on the named forcing-wave
  machine. Interleave or alternate runs when on one machine. Never compare
  timings from different machines as a regression.
- Measure the noise floor by running the same build on both sides (an A/A run)
  before adding a new wall-clock gate. The gate threshold must clear that noise
  without relaxing the absolute budget; if noise is larger, fix the harness or
  machine.
- Use deterministic counters (instructions, allocations, bytes moved, host call
  counts) for ordinary PR checks where they catch the regression. Use release
  wall-clock gates for acceptance; shared CI virtualization is too noisy for
  p99 timing gates, and the headless harness does not render the real editor.
- Keep results in the port's design or findings, not in a new registry. The
  forcing-wave files show the expected form.

### Acceptance

A port must stay within the forcing-wave interactive and memory limits. Any
workflow-specific budget such as first result or cancellation is recorded
before measurement and uses the same worst-of-three rule. Do not copy the
forcing-wave numbers into this document.

A primitive is accepted only when:

- a named workflow cannot be built with the current contract or remains over
  budget after a reasonable composition;
- its smallest general shape covers the workflow without plugin-specific
  semantics;
- its boundary cost, near-limit behavior, cleanup, and contract limits are
  measured and recorded;
- its denial behavior and conformance coverage are defined.

An accepted primitive that misses its gate is fixed or reverted before the port
is complete. A rejected request records the performance or design reason and
the existing alternative.

## Roadmap placement and exit

The port loop starts with R4, R6, and R7. R6 triages UI primitives needed by
live grep, preview, replace, and input. The additional ports and remaining
width review sit in R8.

1. Finish R3.
2. Use R4, R6, and R7 as the first port probes and record their findings and
   performance.
3. In R8, select and port additional real plugins until the agreed primitive
   areas are covered. Revisit the set when a blocker exposes a new general gap.
4. Run the R8 width review from the findings log, port results, and performance
   evidence. Accepted requests are scheduled or implemented one per PR;
   rejected requests keep their reason and alternative.
5. Reassess Phase 4 in R9.

R8 does not promise every Neovim plugin. It exits when the selected ports cover
the agreed primitive areas, every blocker is resolved or deferred with evidence,
and every port and accepted primitive has passed its performance gate.

## References

- [Google SRE book: Monitoring Distributed Systems](https://sre.google/sre-book/monitoring-distributed-systems/)
  for tail latency, percentiles, and histograms.
- [Google Cloud: Measure your SLOs](https://cloud.google.com/architecture/framework/reliability/measure-slos)
  for p50 and p95/p99 latency targets.
- [Communications of the ACM: Metrics That Matter](https://cacm.acm.org/practice/metrics-that-matter)
  for tail latency and the gap between median and p99.
- [AWS Well-Architected: PERF05-BP02](https://docs.aws.amazon.com/wellarchitected/latest/framework/perf05-bp02.html)
  for testing the whole workload at normal and peak load against baselines.
- [Criterion.rs FAQ: CI benchmarks](https://criterion-rs.github.io/book/faq.html)
  for why shared CI wall-clock benchmarks are unreliable and instruction counts
  are more stable.
- [Gungraun: Benchmarking Tips and Best Practices](https://gungraun.github.io/gungraun/latest/html/best_practices.html)
  for deterministic instruction, cache, and memory measurements alongside
  wall-clock validation.
- [The USE Method](https://www.brendangregg.com/usemethod.html)
  for checking utilization, saturation, and errors when diagnosing a gate
  failure.
