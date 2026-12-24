# A local macOS app for testing

This tool assembles an unsigned `Savrion.app` from two existing Mac executables. It uses Node 24.11 or later and the standard library. It does not run either program, download packages, sign code or publish a release.

## Assemble and inspect

Run these commands from the workspace containing this folder. Use a matching pair of release binaries from the same source version, built with the production interface embedded. This example uses `target/release` on a Mac. For a cross-target build point `--with` at its binary directory. The output parent must exist. Choose a fresh destination on every build.

```sh
node packaging/mac/bundle.mjs build --with target/release --out target/Savrion.app
node packaging/mac/bundle.mjs check --with target/release --out target/Savrion.app
plutil -lint target/Savrion.app/Contents/Info.plist
```

The last command is a separate native check on macOS. Run the exact-content check before Finder, a signer or another tool adds any files. It compares with the current source inputs, so use the same checkout and binaries both times.

For extra Mac dependency notices, pass `--notices path/to/mac-dependencies.txt` to **both** commands. The tool appends that text to [the project notices](../notices.txt). It also includes the workspace licence. The existing [licence generator](../licences.mjs) selects the Windows distribution for full texts. A complete inventory of the shipped Mac and interface dependencies, including fonts, bundled native code and required source references, still needs to be generated and reviewed before distribution.

## What goes in the app

```text
Savrion.app/
  Contents/
    Info.plist
    MacOS/
      savrion
      savrion-engine
      savrion-dictation
    Resources/
      Savrion.icns
      LICENSE.txt
      third-party.txt
```

The [desktop launcher](../../apps/desktop/src/link.rs) looks for the engine beside the running desktop executable. The [Tauri configuration](../../apps/desktop/tauri.conf.json) supplies the product name and identifier. The workspace version provides the two version fields. The builder wraps the existing 256-pixel PNG as a single `ic08` icon. See Apple's [bundle structure](https://developer.apple.com/library/archive/documentation/CoreFoundation/Conceptual/CFBundles/BundleTypes/BundleTypes.html) and the [ICNS size mapping](https://github.com/python-pillow/Pillow/blob/main/src/PIL/IcnsImagePlugin.py).

[Header inspection](macho.mjs) accepts 64-bit ARM or Intel Mach-O executables, including universal files with matching architectures. The three programs must agree on each CPU subtype, as must each universal table entry and its slice. Capability flags are excluded from this comparison. It checks slice boundaries, the executable type, a macOS deployment target and an entry point. The highest deployment target of the window and the engine, over all slices, becomes the bundle minimum. The program for speech may need a newer macOS: the window doesn't start it on an older one. This is conservative when Intel and ARM targets differ. See Apple's [Mach-O headers](https://github.com/apple-oss-distributions/xnu/blob/main/EXTERNAL_HEADERS/mach-o/loader.h), [universal headers](https://github.com/apple-oss-distributions/xnu/blob/main/EXTERNAL_HEADERS/mach-o/fat.h) and [Launch Services keys](https://developer.apple.com/library/archive/documentation/General/Reference/InfoPlistKeyReference/Articles/LaunchServicesKeys.html).

The bundle ships no extra libraries. The programs and every architecture are checked for direct library dependencies outside `/usr/lib/` and `/System/Library/`, or a loader other than `/usr/lib/dyld`. A path such as `@rpath` needs review even when the build Mac happens to resolve it. This conservative check can reject valid indirect references. It does not check run-time loading or transitive dependencies. On a Mac, `node packaging/mac/oldest.mjs <Savrion.app>` checks that every library and name is in the macOS that each program is made for. Inspect the programs with `otool -L` and `otool -l` on the build Mac.

Assembly verifies a temporary tree beside the destination, reserves the app name exclusively, then moves the complete Contents directory into place. It copies only the listed files. The executables get mode 0755 on POSIX and all other files get 0644. The checker refuses extra or missing entries, links in the bundle, changed files and incorrect POSIX file modes. Use trusted inputs and a private build directory. Header checks cannot authenticate binaries or prove that libraries resolve, that the embedded interface matches the checkout, or that the programs start.

## Evidence and remaining checks

```sh
node --test --test-isolation=none --test-concurrency=1 packaging/mac/test.mjs
```

On Windows **34 tests passed**. Two directory permission tests require a Unix system and were skipped. The tests use inert headers, a generated PNG, the checked-in icon, synthetic notices and temporary folders. The CLI test runs only Node and limits each call to 20 seconds. The checker rejects an identical desktop and engine, even when only one architecture in a universal build is duplicated. Tests also cover both architectures, an older deployment command, unsupported targets, malformed headers, missing files, source and bundle mismatches, output collisions, altered contents and directory links.

No real Mac executable or Apple tool ran. Repeat on macOS with real matching programs and verify executable permissions, native plist parsing, Finder icon quality, WebKit assets and the engine connection in an isolated test environment. Windows cannot preserve or validate the Mac executable modes. Reassemble on the Mac. This tool leaves any existing signatures on the input bytes alone. It performs no signing, notarization, Gatekeeper validation, installation or update checks. Keep the result local.

## Before testing a download

The builder uses Node and Apple developer tools are useful for inspection. Neither tool is included in Savrion.app. The desktop starts the engine beside it using the absolute executable path. The app does not bundle Git or agents. Project operations need [Git 2.45 or newer](../../crates/git/src/run.rs). Invoking the system Git on a fresh Mac can [trigger Apple’s developer tools prompt](https://developer.apple.com/documentation/xcode/installing-the-command-line-tools). A passing test on a development Mac cannot verify a fresh user's experience.

The local app folder is private to the assembling user. The two binaries might have local ad hoc signatures. Mac downloads are ad-hoc signed and not notarized: there is no Apple Developer account. [package.sh](package.sh) signs the engine and then the app, and packs a `.dmg` and a `.tar.gz`. The manual [Mac downloads workflow](../../.github/workflows/mac-build.yml) runs it for both Macs, and [install.sh](install.sh) installs the `.tar.gz`. [TESTING.md](TESTING.md) has the checks for a real Mac. Before distribution, review permissions and licences. The exact-byte check belongs before signing. Test the final download in a separate clean environment with normal quarantine and Gatekeeper settings. A locally assembled launch does not prove a downloaded copy opens.

## Offline dependency check

Use --reviewed on both the build and check commands for a distribution candidate. Do not combine it with manual --notices. For local-only packaging the original commands remain available. Run the synthetic tests with node --test packaging/mac/test-notices.mjs.

The reviewed mode reads the locked, offline Cargo metadata for each architecture present in the input executables. It follows normal dependencies from the desktop and engine and includes shared packages, embedded fonts and runtime UI packages. Use a trusted workspace with matching installed UI dependencies and the necessary Cargo sources already cached. Missing texts or unreviewed versions stop assembly. Keep the candidate private until source licences, artwork permissions, signing and notarization have been checked.

The objc2 family uses verified workspace notices and MIT terms at the pinned revisions in licences.mjs. The workspace explicitly raises an Apple SDK distribution question. Keep this release private pending review. Generating notices does not resolve that question.
