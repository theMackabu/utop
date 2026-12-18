# utop

utop is an activity monitor for macOS, built with GPUI. It shows processes as a tree beside live CPU, GPU, memory, disk and network graphs.

With Rust and Xcode's Metal toolchain installed, build the app from the checkout.

```sh
./scripts/package.sh
open dist/utop.app
```

The script also writes a disk image to `dist/`. Press ⌘K for commands and ⌘, for settings.
