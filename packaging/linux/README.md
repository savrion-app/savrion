# Savrion folder for Linux x86-64

Private prototype. It assembles a local folder from an existing Linux build. It does not install anything, start the app, change desktop settings or register an updater.

## Build and test a private package

Follow the [Linux desktop trial checklist](NATIVE.md) for the build, fixtures, offline transfer and optional X11 and Wayland checks. It is the single source for the required staging path and commands. The desktop entry refers to absolute paths. Reassemble for a different destination.

The [desktop](../../apps/desktop/src/link.rs) finds its engine beside the running executable. The virtual-display trials use a temporary home and a pretend agent. Keep package metadata on the build VM.

## What goes in

- Two x86-64 ELF executables, the 256-pixel Savrion PNG and a desktop entry. The packager checks that the program header table and loadable segments fit in each file and that the entry point falls inside executable bytes. The desktop entry passes no URLs or file arguments and requests no terminal.
- `LICENSE.txt`, the reviewed dependency list `THIRD_PARTY.md` and `third-party.txt`. The latter includes asset notices, interface licences, fonts and normal Rust dependencies reachable from the desktop and engine in the supplied Linux metadata. It adds source links and uses the reviewed attribution files for known missing licence texts. Keep those mappings aligned with [the existing generator](../licences.mjs). No build metadata is copied.
- Missing notices, an unreviewed external crate, stale UI packages and ambiguous desktop entry paths block packaging. Existing destinations are refused. If writing fails partway, discard only that failed test output after inspection and select a fresh destination.

## Limits

The synthetic checks use invented packages and headers. They cannot establish Linux compatibility, executable provenance or permission to distribute the app. Verify generated notices and try the package on a disposable Linux VM before making release claims.
