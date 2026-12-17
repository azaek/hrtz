# Ported code

hrtz supports one mouse family at a time. Support for more mice is to be ported from OpenMouse's
[`mouse-protocol`](https://github.com/OpenMouse-Project/mouse-protocol) (AGPL-3.0-or-later): the
driver logic translated to Rust, never their package bundled.

Each ported file opens with a notice giving the upstream file and commit, "translated to Rust and
modified", the date, the copyright of the OpenMouse contributors, and AGPL-3.0-or-later. This list
keeps every port with its upstream commit, so later fixes there can be compared and brought over.

| hrtz file | Upstream file | Upstream commit | Ported |
|---|---|---|---|
| `src-tauri/src/mice/hidpp/protocol.rs` | `src/logitech/index.ts`, with constants from `src/drivers/logitech/hidpp.ts` and `src/drivers/vendors.ts` | `c3b1bc20866fbef3a27b37ad020887607d6dbbf2` | 2026-10-18 |
| `src-tauri/src/mice/hidpp/onboard.rs` | `src/drivers/logitech/onboard-profiles.ts` | `c3b1bc20866fbef3a27b37ad020887607d6dbbf2` | 2026-10-18 |
| `src-tauri/src/mice/hidpp/driver.rs` | `src/drivers/logitech/hidpp.ts` | `c3b1bc20866fbef3a27b37ad020887607d6dbbf2` | 2026-10-18 |
| `src-tauri/src/mice/hidpp/buttons.rs` | `src/drivers/logitech/onboard-profiles.ts` (the button records) | `c3b1bc20866fbef3a27b37ad020887607d6dbbf2` | 2026-10-18 |
| `src-tauri/src/mice/hidpp/models.rs` | `src/logitech/index.ts`, `src/drivers/vendors.ts` (product IDs) | `c3b1bc20866fbef3a27b37ad020887607d6dbbf2` | 2026-10-18 |
| `src-tauri/src/mice/hidpp/fixtures.rs` | `src/drivers/logitech/onboard-profiles.test.ts` (the captures) | `c3b1bc20866fbef3a27b37ad020887607d6dbbf2` | 2026-10-18 |
| `src-tauri/src/mice/hidpp/tests.rs` (the protocol and profile tests) | `src/drivers/logitech/hidpp.test.ts`, `onboard-profiles.test.ts` | `c3b1bc20866fbef3a27b37ad020887607d6dbbf2` | 2026-10-18 |
| `src-tauri/src/mice/compx/atk.rs` | `src/drivers/atk/hid.ts`, `products.ts`, `device-catalog.generated.ts`, `src/atk/index.ts` | `c3b1bc20866fbef3a27b37ad020887607d6dbbf2` | 2026-11-10 |
| `src-tauri/src/mice/compx/atk_dpi.rs` (each ATK sensor's DPI stage) | `src/atk/index.ts` | `c3b1bc20866fbef3a27b37ad020887607d6dbbf2` | 2026-11-13 |
| `src-tauri/src/mice/compx/sim.rs` (the simulated ATK's answers and memory layout) | `captures/atk-a9-plus-nk/*.json` | `c3b1bc20866fbef3a27b37ad020887607d6dbbf2` | 2026-11-10 |
| `src-tauri/src/mice/holtek.rs` (Holtek's settings channel, its read and its answer, from the notes; no code) | `docs/redragon-m612-testing.md`, `docs/redragon-m724-testing.md` | `c3b1bc20866fbef3a27b37ad020887607d6dbbf2` | 2026-12-10 |
| `src-tauri/src/mice/bitmouse/protocol.rs` (ATK's BITMOUSE frames, the questions and how their answers read) | `src/bitmouse/index.ts`, `src/drivers/atk/bitmouse-hid.ts` | `d2b86affbfef125f9a3cac310931b872416c9d16` | 2026-12-16 |
| `src-tauri/src/mice/bitmouse/mod.rs` (the read, after the driver's status read; the memory reads are ATK HUB's own) | `src/drivers/atk/bitmouse-hid.ts` | `d2b86affbfef125f9a3cac310931b872416c9d16` | 2026-12-16 |
| `src-tauri/src/mice/bitmouse/driver.rs` (the writes and their read-back, the DPI stages as its stage table holds them) | `src/drivers/atk/bitmouse-hid.ts`, `src/bitmouse/index.ts` | `d2b86affbfef125f9a3cac310931b872416c9d16` | 2026-12-17 |
| `src-tauri/src/mice/bitmouse/catalog.rs` (generated: the models by CID/MID, the cable and receiver IDs) | `src/bitmouse/index.ts` | `d2b86affbfef125f9a3cac310931b872416c9d16` | 2026-12-16 |
| `src-tauri/src/mice/bitmouse/tests.rs` (the captured ATK ZERO answers) | `src/drivers/atk/bitmouse-protocol.test.ts` | `d2b86affbfef125f9a3cac310931b872416c9d16` | 2026-12-16 |

Zaopin's protocol (`mice/compx/`) wasn't ported: it was worked out from the mouse itself and its own
app. ATK's mice use the same channel; what's ATK's own (how it's asked which model it is, the
U2 Plus's IDs and limits, what its app writes and how) is in `atk.rs`, and the driver uses it for an
ATK only. The Logitech driver keeps OpenMouse's rules where hrtz has the same need, and differs where
hrtz does: it never switches the mouse to host mode, so every setting goes into the onboard profile,
and it opens the short and long HID++ collections apart, as Windows lists them.
