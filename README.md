# ArcMelt 0.2 experimental source

Windows CLI prototype for authorized, disposable FreeArc archives. It uses FARC 1.3.0's documented forward-only stream API and Windows sparse-file zeroing. NOT a game installer. Does not execute setup.exe or install third-party codecs. No compatibility claim for any specific repack. No Windows build/test was possible in the authoring environment.

## Build
Install Rust and Visual Studio C++ build tools, then `cargo build --release`.

## Test on a disposable sample first
```
.\target\release\arcmelt.exe sample.arc unused --inspect
.\target\release\arcmelt.exe sample.arc output-test --extract
.\target\release\arcmelt.exe disposable-copy.arc output-melt --destroy-source
```
Compare all output hashes to the normal extraction. Inspect the source's Size on disk before and during a destructive test. Use an NTFS volume; the reported zeroed byte ranges are NOT a measurement of physical allocation. Some volumes/configurations may not reclaim space as expected. Output directories must not exist.

## Important risks
The reader zeros 8 MiB aligned prefixes after bytes have entered the decoder's buffer, not after output CRC verification. A failure, unsupported codec, interruption, insufficient output space or corrupt archive can destroy the source without producing complete output. No rollback or resume. The metadata tail is preserved. The remaining sparse file is deliberately not unlinked automatically. CRC checking is enabled for output, but cannot undo prior deletion. RAM target is a request to the decoder, not a hard cap. Inspect mode checks metadata only. Built-in codecs only; external codecs and installer steps not implemented. No GUI or executable is included. Do not use this on your only copy or on untrusted downloads.

API references: https://docs.rs/farc-core/1.3.0/farc_core/pipeline/fn.extract_archive_from_stream.html and https://docs.rs/farc-core/1.3.0/farc_core/format/fn.open_archive_from_tail.html
