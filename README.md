# cranelift + aws-lc-sys link failure on macOS arm64

Minimal reproduction for
[rustc_codegen_cranelift#1520](https://github.com/rust-lang/rustc_codegen_cranelift/issues/1520).
Related downstream report: [reqwest#2916](https://github.com/seanmonstar/reqwest/issues/2916).

## Summary

When the `dev` profile is compiled with the cranelift backend on macOS
arm64, cranelift-emitted rlibs are missing the Mach-O **platform load
command** (`LC_BUILD_VERSION` / `LC_VERSION_MIN_MACOSX`). Xcode 15+'s
new linker (`ld-1230.x`, the one that replaced the classic `ld64`)
reacts by silently **dropping any static archive that appears after
such an rlib on the link line** — including aws-lc-sys's
`libaws_lc_*_crypto.a`, which is pulled in transitively by anything
using rustls with the `aws-lc-rs` backend (reqwest, google-cloud-auth,
tonic, …).

The build fails with undefined-symbol errors for symbols that `nm`
confirms ARE defined (as `T`) inside the archive the linker just
dropped.

## Environment

| item                  | value                               |
| --------------------- | ----------------------------------- |
| host                  | macOS 26.4.1 (arm64)                |
| linker                | `ld-1230.1` (Xcode 15+ / Xcode 26)  |
| rustc                 | 1.97.0-nightly (2026-04-20)         |
| cranelift             | `rustc-codegen-cranelift-preview`   |
| aws-lc-rs             | 1.16.3 (pulls aws-lc-sys + aws-lc C)  |

## Reproduce

```sh
cd cranelift-awslc-repro

# 1. Confirm the workaround build passes (per-package LLVM overrides on).
cargo build
# => compiles; `./target/debug/cranelift-awslc-repro` prints a SHA-256.

# 2. Remove the workaround: comment out (or delete) the three
#    [profile.dev.package.*] tables in .cargo/config.toml so the entire
#    dev profile — aws-lc-rs, aws-lc-sys, rustls included — is built
#    with cranelift.

cargo clean
cargo build
# => link fails with:
#
# ld: Undefined symbols:
#   _aws_lc_0_NN_0_SHA256, referenced from: ...
#   _aws_lc_0_NN_0_SHA384, referenced from: ...
#   _aws_lc_0_NN_0_SHA512, referenced from: ...
#   (plus ~dozens more aws_lc_* symbols)
# clang: error: linker command failed with exit code 1
```

The archive containing those symbols is still on disk and still
contains them:

```sh
# Find the archive the build pulled in:
fd 'libaws_lc_.*_crypto\.a' target | head -1
# e.g. target/debug/build/aws-lc-sys-<hash>/out/build/libaws_lc_0_40_0_crypto.a

# Confirm the "missing" symbols are defined inside it:
nm -gU "$(fd 'libaws_lc_.*_crypto\.a' target | head -1)" \
  | rg ' T _(aws_lc_[0-9_]+_)?SHA(256|384|512)$'
# prints `T` entries for each symbol the linker claimed was undefined.
```

## Workaround (what this repo ships with)

From reqwest#2916: force the crates that bind against aws-lc-sys's
static archive onto the LLVM backend, keep cranelift for everything
else. In `.cargo/config.toml`:

```toml
[profile.dev]
codegen-backend = "cranelift"

[profile.dev.package.aws-lc-rs]
codegen-backend = "llvm"

[profile.dev.package.aws-lc-sys]
codegen-backend = "llvm"

# Include rustls too if your dep graph has it — it calls into aws-lc-rs
# for digest/HMAC, so its rlib can also sit in front of the archive on
# the link line.
# [profile.dev.package.rustls]
# codegen-backend = "llvm"
```

Forcing those three onto LLVM gives their rlibs a well-formed Mach-O
header (with the platform load command) and Xcode's linker stops
dropping the archive. Everything else keeps cranelift for the
incremental-build speedup.
