# timex-scld

The Timex SCLD (Semi-Custom Logic Device), the video chip of the TC2048,
TC2068 and TS2068, as a Rust crate you can use on its own.

| Crate | Registry |
|---|---|
| [`emu198x-timex-scld`](https://github.com/emu198x/timex-scld/tree/main/crates/emu198x-timex-scld) | [crates.io](https://crates.io/crates/emu198x-timex-scld) |

Part of [Emu198x](https://emu198x.github.io/), a family of cycle-accurate
retro-computing emulators. The TC2048 and TS2068 use it.

## What it models

The SCLD holds the CPU clock for accesses to the display RAM, but not for
port requests as the 48K's ULA does. It has the documented video modes selected
by port `$FF`:

- **Mode 0:** primary 256x192 bitmap with 8x8 attributes.
- **Mode 1:** secondary 256x192 bitmap with 8x8 attributes.
- **Mode 2:** primary bitmap with a separate attribute for each 8x1 cell.
- **Mode 6:** 512x192, alternating primary and secondary eight-pixel
  columns, with complementary ink and paper, bright and flash off, and the
  border fixed to paper.

Port `$FF` bits 0-2 select the mode, bits 3-5 select the mode-6 ink, bit 6
disables interrupts, and bit 7 selects the external memory source, which the
owning machine interprets. A read of port `$FE` returns bits 7 and 5 as 0.

It implements the `Ula` trait from `emu198x-bus-sinclair-zx-spectrum` over
the shared video engine in `emu198x-sinclair-zx-spectrum-ula`, and adds the
variant's own contention and port decoding. The machine ticks it every
half-cycle before the CPU and reads its pins between ticks. It renders palette
indices; RGBA conversion is a separate stage. `frame_timing()` reports the
PAL or TS2068 configuration last attached, and the `TIMING_TS2068` constant
lets owners share that metadata.

It models one SCLD, with PAL and NTSC timing for the TC2048/TC2068 and the
TS2068. The source does not distinguish chip revisions, and I have not
checked whether any revision behaves differently.

## Using it

```rust
use emu198x_timex_scld::TimexScld;

let mut scld = TimexScld::new();
scld.write_ff(0x06); // mode 6: 512x192
assert_eq!(scld.video_mode(), 6);
```

The [API documentation](https://docs.rs/emu198x-timex-scld) is on docs.rs.

### Save states

The saved engine state restores with the 48K timing fallback, so the owner
must call `reattach_config` with its board's PAL or NTSC configuration after
every restore. The register in port `$FF` survives the restore.

Version 0.2 preserved the video engine's pending fetches, border output latch,
VidEN and falling-edge phase and address, and changed the binary layout from
0.1. Callers must version their enclosing save format and reject older
payloads before decoding. The mode-6 corrections (column order,
complementary paper and border, bright and flash disabled) follow the TS2068
Technical Manual, Table 3.2.2-1 and section 5.2.3. They change pixels
without changing serialized fields. Emu198x's Timex runtimes use snapshot v18
and reject v17 rather than promise the old continuation.

## How it is checked

The crate has unit tests in its source and no test directory. The source
cites the TS2068 Technical Manual for some of them; the rest name no source.


| Area | Checked against |
|---|---|
| TS2068 frame metadata: 14.112 MHz crystal, 262 lines | *TS2068 Technical Manual*, sections 2.1.8.2 and 2.1.8.3 (cited on the constant) |
| Frame period matches the hardware counter for PAL and NTSC | The engine's own counter; no outside source named |
| The CPU clock stops high for a contended memory access, and never while `/IORQ` is active | *TS2068 Technical Manual*, section 2.1.8.2 and Table 2.1.8-1; the counts and the wait in T1 of a port access are not in it, see below |
| Port `$FE` read, bits 7 and 5 as 0 | *TS2068 Technical Manual*, section 2.1.13.2, page 50 |
| Reattaching the timing configuration keeps the port `$FF` register | No source named |
| A committed memory access suppresses contention | Smith, chapter 18, figure 18-15 |

The source says the Timex "has boot and golden tests and no contention
oracle at all". No test here compares the crate with a recording from a real
Timex machine.

## Known accuracy bugs

Every Emu198x chip shares one issue tracker, in the
[emulator's repository](https://github.com/emu198x/emu198x/issues?q=is%3Aissue%20is%3Aopen%20label%3Achip%3Atimex-scld),
where this chip's issues carry the `chip:timex-scld` label. This list was
last checked against it on 10 December 2026.

None that I know of.

## Uncertainties

These are places where I don't know that the crate is right.

- **Reserved modes 3, 4, 5 and 7.** The manufacturer's mode table reserves
  them. The crate still produces output for them, which is compatibility
  behaviour and not evidence of four more documented modes.
  ([emu198x#2519](https://github.com/emu198x/emu198x/issues/2519))
- **Contention and colour output of the supported modes.** Verifying them
  against board evidence is open work.
  ([emu198x#2519](https://github.com/emu198x/emu198x/issues/2519))
- **Whether the SCLD shows a refresh or fetch artefact.** The documented
  Ferranti snow mechanism alone does not establish the result for this chip.
  ([emu198x#2519](https://github.com/emu198x/emu198x/issues/2519))
- **When the CPU clock is held.** The *TS2068 Technical Manual* (section
  2.1.8.2) says the clock stops high while the CPU addresses the display RAM and
  the video logic needs it. It doesn't say at which counts of a line that starts
  and ends. The crate assumes the Ferranti 6C001's counts (Smith, chapter 18),
  moved four pixels earlier because its fetches are modelled four pixels earlier.
  It also holds T1 of a port access whose address is in the contended range. That
  is an inference: no strobe is active yet, so the chip can only see the address.

## Not modelled

- **Refresh snow.** The SCLD shares the Ferranti DRAM design and likely
  snows in standard mode, but its interaction with the hi-res and hi-colour
  fetch paths is unverified, so the crate does not model it yet.

## Reporting a difference from real hardware

Open an issue on
[emu198x/emu198x](https://github.com/emu198x/emu198x/issues/new/choose),
whether you use this crate on its own or inside the emulator. This
repository takes pull requests but not issues, so that every report is in
one place and nobody has to know which chip is at fault before filing.

The most useful reports name the Timex model, include the program or port
sequence, and say what real hardware does and how you know: a manual page, a
recording, or a measurement.

## Contributing

See the [contributing guide](https://github.com/emu198x/.github/blob/main/CONTRIBUTING.md).
A fix should cite the hardware source it follows and come with a test that
fails without it.

## Releases and licence

The crate is versioned on its own and bumps only when it changes; see the
[changelog](https://github.com/emu198x/timex-scld/blob/main/crates/emu198x-timex-scld/CHANGELOG.md).
Releases go through release-plz: merging its release pull request tags the
crate and publishes it.

Licensed under MIT or Apache-2.0, whichever you prefer. The repository's
`docs/provenance.md` says how we checked the code.
