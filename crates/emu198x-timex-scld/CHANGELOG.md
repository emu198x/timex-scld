# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.3.3](https://github.com/emu198x/timex-scld/compare/emu198x-timex-scld-v0.3.2...emu198x-timex-scld-v0.3.3) - 2026-12-30

### Added

- say how long the Timex SCLD leaves the CPU alone

## [0.3.2](https://github.com/emu198x/timex-scld/compare/emu198x-timex-scld-v0.3.1...emu198x-timex-scld-v0.3.2) - 2026-12-24

### Added

- offer the crate under MIT or Apache-2.0

## [0.3.1](https://github.com/emu198x/timex-scld/compare/emu198x-timex-scld-v0.3.0...emu198x-timex-scld-v0.3.1) - 2026-12-24

### Fixed

- stop the Timex CPU clock only for display memory

## [0.3.0](https://github.com/emu198x/timex-scld/compare/emu198x-timex-scld-v0.2.1...emu198x-timex-scld-v0.3.0) - 2026-12-08

### Dependencies

- *(deps)* bump emu198x-sinclair-zx-spectrum-ula from 0.2.1 to 0.3.0

### Fixed

- [**breaking**] keep Timex snapshots readable with ULA 0.3

## [0.2.1](https://github.com/emu198x/timex-scld/compare/emu198x-timex-scld-v0.2.0...emu198x-timex-scld-v0.2.1) - 2026-11-03

### Fixed

- report selected Timex frame timing and correct video modes

## 0.2.0

### Fixed

- Preserve pending video fetches, the border output latch and pipeline phase
  through the shared ULA engine 0.2.0. The positional serialized layout changes;
  callers must version their enclosing saves and reject older payloads before
  decoding. Hardware stepping and rendering algorithms are unchanged.

## 0.1.0

### Added

- Implements the `Ula` trait from `emu198x-bus-sinclair-zx-spectrum` over the
  engine in `emu198x-sinclair-zx-spectrum-ula`, where both moved from the
  family's glue crate; the crate no longer depends on `common-sinclair-zx-spectrum`.
- First release under the `emu198x-timex-scld` name. Until now the crate was
  `timex-scld`, versioned with the Emu198x suite and unpublished; the entries below are from that name.

## [0.2.0](https://github.com/emu198x/emu198x/releases/tag/timex-scld-v0.2.0) - 2026-06-04

### Other

- *(release)* independent per-machine versioning, baseline 0.2.0
- Open Emu198x for public release
- Run rustfmt across the workspace
- Add Pentagon, Scorpion ZS-256, and Timex SCLD variant ULAs
