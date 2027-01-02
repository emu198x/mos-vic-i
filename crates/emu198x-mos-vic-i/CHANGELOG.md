# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.4](https://github.com/emu198x/mos-vic-i/compare/emu198x-mos-vic-i-v0.1.3...emu198x-mos-vic-i-v0.1.4) - 2027-01-02

### Fixed

- *(mos-vic-i)* leave multicolour characters alone in reverse video
- *(mos-vic-i)* show reverse video two pixels after the other colours
- *(mos-vic-i)* put raster effects where the real chip shows them

## [0.1.3](https://github.com/emu198x/mos-vic-i/compare/emu198x-mos-vic-i-v0.1.2...emu198x-mos-vic-i-v0.1.3) - 2026-12-30

### Performance

- run many cycles of the VIC at once

## [0.1.2](https://github.com/emu198x/mos-vic-i/compare/emu198x-mos-vic-i-v0.1.1...emu198x-mos-vic-i-v0.1.2) - 2026-12-22

### Added

- *(mos-vic-i)* expose the byte the chip is fetching

## [0.1.1] - 2026-12-02

### Changed

- Released from its own repository, [emu198x/mos-vic-i](https://github.com/emu198x/mos-vic-i), with its history. No change to the code since 0.1.0.

## 0.1.0

### Added

- First release under the `emu198x-mos-vic-i` name. Until now the crate was
  `mos-vic-i`, versioned with the Emu198x suite and unpublished; the entries below are from that name.

## [0.2.0](https://github.com/emu198x/emu198x/releases/tag/mos-vic-i-v0.2.0) - 2026-06-04

### Other

- *(release)* independent per-machine versioning, baseline 0.2.0
- rustfmt the workspace clean
- clear remaining workspace clippy issues
- workspace clippy autofix sweep
- *(vic-20)* extract VIC 6560/6561 into mos-vic-i chip crate
