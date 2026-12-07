# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Adds `--format` with the options: `badge` (default) and `full`.
  The new `full` output is in the format: `{ "filename1": { status: "Passed"|"Failed"|"Skipped", reason?: "..." }, "filename2": ... }`,
  where `reason` is only available for the `Failed`/`Skipped` statuses.
- Adds `--commit` to specify the spec repo commit to check out.

### Changed

- The default spec version was bumped to `1.4`
- Existing spec checkouts (`--specification-dir`) will now be
  tested against `--branch` and `--commit`.
- An empty `--specification-dir` is now cloned into, like one that
  does not exist yet.

## [0.1.11] - 2026-04-16

### Fixed

- Fixes a race condition in `spectool test` where `Arc::try_unwrap` on the
  timing accumulators could panic because worker closures still held live
  `Arc` clones when the main thread reached the summary stage.

## [0.1.10] - 2026-03-16

### Added

- Adds `--strict` flag to `spectool test` to fail with a non-zero exit code
  when any tests fail.

### Changed

- Updates Sprocket `-e` flag to `-t` in `README.md` examples.

## [0.1.9] - 2026-03-16

### Added

- Adds `--output-file` flag to `spectool test` for reading outputs from a
  specified file path instead of the default `outputs.json` in the working
  directory. Supports `~{target}` substitution.

## [0.1.8] - 2026-01-08

### Changed

- Changes the tool to write logs to standard error.

## [0.1.7] - 2026-01-08

### Changed

- Changes badge color threshold from `95%` back to `100%` conformance for `brightgreen`.

## [0.1.6] - 2026-01-04

### Changed

- Changes badge color threshold from `100%` to `95%` conformance for `brightgreen`.

## [0.1.5] - 2026-01-03

### Changed

- Splits timing statistics into four categories based on expected vs. actual
  test outcomes (expected pass/test pass, expected pass/test fail, expected
  fail/test pass, expected fail/test fail).

## [0.1.4] - 2026-01-03

### Added

- Added multicore support for `test`. By default, all cores are now used
  (configurable with the `--n-cpu` flag).

### Changed

- Changes test performance metric from average time to median time.

## [0.1.3] - 2026-01-02

### Changed

- Adds a `--version` argument.

## [0.1.2] - 2026-01-01

### Changed

- Tests failing no longer returns a non-zero exit code (the command still
  worked) successfully.

## [0.1.1] - 2026-01-01

### Changed

- Adds the remote repository option.

## [0.1.0] - 2026-01-01

### Added

- Initial version released.

[unreleased]: https://github.com/openwdl/spectool/compare/v0.1.11...HEAD
[0.1.11]: https://github.com/openwdl/spectool/compare/v0.1.10...v0.1.11
[0.1.10]: https://github.com/openwdl/spectool/compare/v0.1.9...v0.1.10
[0.1.9]: https://github.com/openwdl/spectool/compare/v0.1.8...v0.1.9
[0.1.8]: https://github.com/openwdl/spectool/compare/v0.1.7...v0.1.8
[0.1.7]: https://github.com/openwdl/spectool/compare/v0.1.6...v0.1.7
[0.1.6]: https://github.com/openwdl/spectool/compare/v0.1.5...v0.1.6
[0.1.5]: https://github.com/openwdl/spectool/compare/v0.1.4...v0.1.5
[0.1.4]: https://github.com/openwdl/spectool/compare/v0.1.3...v0.1.4
[0.1.3]: https://github.com/openwdl/spectool/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/openwdl/spectool/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/openwdl/spectool/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/openwdl/spectool/releases/tag/v0.1.0
