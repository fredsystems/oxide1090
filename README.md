# oxide1090

oxide1090 is a drop-in Rust replacement for [readsb](https://github.com/wiedehopf/readsb), the
ADS-B / Mode S decoder: same binary name, same command-line flags, same network protocols, same
files on disk, and the same persistent-state format, targeting parity with readsb commit
`6a8287d7ad275fd3663918c74e6a7c2765b06a7e`.

Licensed under the GPL-3.0-or-later, the same licence as readsb. See [COPYING](COPYING) and
[LICENSE](LICENSE).

## Development

Enter the Nix dev shell with `direnv allow` (or `nix develop`), then run the full verification
suite with:

```bash
cargo xtask ci
```
