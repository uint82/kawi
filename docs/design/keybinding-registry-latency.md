# Keybinding registry latency gate

This note records release latency results for the keybinding registry
migration.

## Pre-cutover baseline

Recorded on 2026-12-30 at commit `6f8479e9` on the
[forcing-wave test machine](plugin-forcing-wave.md#test-machine-and-files),
with normal desktop processes running. The spike ran three times with 1,000
samples per measurement and run:

```sh
cargo test --release -p kawi --test fuzzy_gate keymap_plugin_edit_latency_spike -- --ignored --nocapture --test-threads=1
```

| Run | Plugin edit p99 | Baseline edit p99 | Added edit p99 |
| --- | ---: | ---: | ---: |
| 1 | 5.035 ms | 3.867 ms | 1.168 ms |
| 2 | 4.079 ms | 2.367 ms | 1.711 ms |
| 3 | 4.213 ms | 3.135 ms | 1.078 ms |

All three runs passed the 5 ms `KEY_ADDED_LIMIT`. The worst added p99 was
1.711 ms.
