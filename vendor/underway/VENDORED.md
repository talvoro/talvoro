# Vendored: underway 0.2.0

This directory is the published crates.io package of [Underway](https://github.com/maxcountryman/underway), unpacked as is, with one change. Its `LICENSE-MIT` and `LICENSE-APACHE` files are kept. The root `Cargo.toml` points Cargo at this copy through `[patch.crates-io]`; our crates still depend on `underway = "0.2"`.

| | |
| :--- | :--- |
| Upstream version | `underway` 0.2.0 |
| Source | `https://static.crates.io/crates/underway/underway-0.2.0.crate` |
| SHA-256 of the `.crate` (matches the crates.io index `cksum`) | `23fb5ddbfb7aa972b046337c7392bd6c6f6571381bb57fb60632a1bd5573bb03` |
| Upstream commit (`.cargo_vcs_info.json`) | `207999d3fd1d28bcf06b9222ef1659fa34cf4cef` |

## The change

One line in `Cargo.toml`, in `[dependencies.sqlx]`:

```diff
-    "runtime-tokio-rustls",
+    "runtime-tokio",
```

Nothing else differs from the tarball. The code is not formatted, linted, or edited, and this file is the only addition. The crate is excluded from the workspace, so `cargo fmt --all` and `cargo clippy --workspace` do not touch it.

## Why

`runtime-tokio-rustls` turns on SQLx's `tls-rustls-ring`, which uses the bundled `webpki-roots` certificate store. Cargo features only add up, so our crates cannot turn it off. With both that store and our `tls-rustls-ring-native-roots` on, SQLx trusts the bundled store as well as the operating system's roots. Talvoro trusts only the operating system's roots, so TLS must come only from the SQLx features in the root `Cargo.toml`. This change also keeps `webpki-roots` (`CDLA-Permissive-2.0`) out of the dependency tree.

## Removal

Delete this directory and the `[patch.crates-io]` entry when an Underway release lets the caller choose the SQLx TLS backend (for example, by not turning on a TLS feature itself). Check with `cargo tree -i webpki-roots --all-features`, which must find nothing.

## Updating

Do not edit files here by hand. To move to a new version, unpack the new `.crate`, check its SHA-256 against the crates.io index, apply only the change above, and update the table.
