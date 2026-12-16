# Seven reference trees

The source ZIP contains 1,661 files and 218 directory records. The three separately supplied notes add three files. The automated pass decoded 1,484 repository text files covering 423,904 lines including generated files, counted declarations, guard sites and topical matches, and hashed all inputs. See inventory.csv, analysis.csv and archive.sha256. Chunk rows are 1-based and include their last line. Binary rows have dimensions or a prefix fingerprint. The text matcher is approximate. There was no exhaustive human-equivalent line review, individual media consumer audit or execution of the donor products. Only audio test data was used in a local decoder evaluation.

| Repository | License | Text files | All files | Lines |
|---|---|---:|---:|---:|
| altitude | Apache 2 | 30 | 31 | 4,787 |
| OpenSkydive | MIT | 117 | 193 | 13,510 |
| ceramic | MIT with notices | 125 | 130 | 19,496 |
| freefall | MIT | 595 | 630 | 260,372 |
| localdive | Apache 2 | 231 | 244 | 39,929 |
| opendive | MIT | 76 | 80 | 25,163 |
| opensky | MIT | 310 | 353 | 60,647 |

## Decisions by failure mode

Paths are relative to each original tree. The source archive stays separate. These are static readings and proposed parity tests. The tests actually run are listed in BENCHMARKS.md.

| Source | Successful path | Failure to preserve or prevent | Flash decision and next test |
|---|---|---|---|
| altitude/Sources/AltitudeCore/Agent.swift 52–210, CLIModels.swift 44–100, Context.swift 19–74 | User request starts one loop, a warm CLI streams a reply and a player consumes actions | A second request cancels the first step. The Boolean player result is discarded. A missing say field can trigger rescans | Use separate workers, an append-only speech channel and a single operation per turn. Split every UTF-8 boundary and withhold the final operation. See contracts.rs, wire.rs and altitude.csv for all 47 feature IDs |
| freefall/src/freefall/brain/loop.py 881–910, 1716–1753 and tests/test_voice_e2e.py 1–47 | A command passes the gate, reaches the client and has a distinct verification phase | Interrupt or repeated mutation must stop before dispatch. The recorded transcript fixture is distinct from a live ASR measure | Check atomic cancellation before effect. Treat unknown press outcomes as unresolved. Exercise disconnection immediately after an accepted mutation on Mac. The WAV experiment used our own streaming decoder |
| opensky/app/controls/guard.js 142–192 and numbers.js 16–65 | Match the requested control, review, compare again and act | Approval becomes invalid if the target patch changes. Badge location can differ from actual bounds | Air gap between visible label and private object reference. Single-use grant and AX preflight. Add image patch matching before any future coordinate fallback. Regression target in test/control-guard.test.js |
| localdive/src/localdive/agent/decision.py 59–166, loop.py 253–286 | Build scoped candidate options, compare state and ground a decision | Signature can change between selection and action. A tiny changed digit can disappear during grayscale downsampling | Preserve object identity and reject duplicate labels. Keep raw state private. Test a change after approval with the same coarse luma. See tests/test_decision_agent.py |
| opendive/src/core/policy.ts 129–205, frameDiff.ts 18–80 | A typed operation is assessed relative to its command and prior interactions | A shortcut following text entry can execute a consequence the original insert did not authorize | No raw shell or arbitrary keyboard path in the desktop protocol. Review inserts and presses separately. Add a terminal-specific fixture before offering Return or hotkeys |
| OpenSkydive/Sources/OpenSkydive/ExactLabel.swift 57–88 and LocalDraft.swift 45–75 | Resolve a unique literal label, validate identity, compare a speculative result to the final request | Two labels, a truncated scene or a superseding utterance should invalidate the choice | Reject ambiguous IDs and equal normalized labels of the same role. The current node cap can still hide duplicates. Require explicit distinct ancestors and truncation bits before relaxing review |
| ceramic/Sources/VoiceApp/Focus.swift 26–48 and ModelStore.swift 12–74 | Validate editor identity and selection, compare the resulting string, verify model files independently | An unrelated edit, changed selection or partially downloaded set can look successful | Only write a verified empty field and compare its value. Stream file checksums before promotion. Future tests need selection replacement, normalization, Unicode composition and cache rollback |

## Parity boundaries

The original engineering and interaction inputs carry the longer feature ledger and product journeys. Neither that ledger nor the file inventory is a claim of feature parity. Upstream model assets, recorded UI demos, benchmark fixtures, platform drivers, compiled clients and alternate packaging were left out of this source tree. The reusable lessons here are conditions for making a decision, timing boundaries and regression scenarios. No donor repository is required for a build.
