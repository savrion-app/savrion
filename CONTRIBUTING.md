# Helping with Savrion

## Share a bug or idea

Include the version, what you tried, what you expected and what happened. The app’s feedback button opens a GitHub page with your text in the URL. Remove private details before opening it.

Choose **Issues → New issue** and select **Report a bug** or **Suggest an idea**. A small example helps. Replace private names, code and paths before sharing. Leave out credentials, full chats and raw logs. For questions, use [Discussions](https://github.com/savrion-app/savrion/discussions/categories/q-a). See [getting help](SUPPORT.md) for what to expect.

If an agent bypassed a permission or a secret leaked, [report it privately](SECURITY.md).

Issues labelled **good first issue** are small and self-contained. Comment before you start, so two people don’t work on the same thing.

## Change the app

1. Discuss larger changes in an issue first. Read [how the parts fit together](docs/PARTS.md) and [what still needs testing](docs/GAPS.md).
2. Follow the [Windows build steps](README.md#build-on-windows). Keep each pull request focused on one change. Add a failing test for a bug before fixing it.
3. Describe what changed, how you tested it and what remains untested. The pull request form asks for this. Mention any help from coding agents. Review their work yourself.
4. Savrion is maintained by a very small team, so a review can take a while. A focused change with tests is the quickest to review.

## Check your change

Use the pretend agent, temporary projects and isolated settings. Keep tests headless or off screen. Keep your personal chats, sign-ins and running app separate.

```powershell
npm --prefix ui run build
npm --prefix ui test
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo build --workspace --examples --locked
cargo test --workspace --locked
```

For interface changes, use Microsoft Edge with `npm --prefix ui run test:click` and `npm --prefix ui run sizes`. Check dark and light themes, keyboard use and a small window. Change protocol types in `crates/protocol`, which generates `ui/src/protocol.ts`.

## Check the installer and updates

Use a disposable Windows x64 machine. Complete the [Windows build](README.md#build-on-windows) first. You also need NSIS 3 and the .NET Framework 4 C# compiler. If NSIS is outside its usual location, set `MAKENSIS` to the full path of `makensis.exe`.

The update test needs Python 3 available as `python`, with `psutil` accessible in isolated mode. The first command checks this. The other two install temporary test copies.

```powershell
python -I -c "import psutil"
node packaging/test.mjs
node packaging/test-update.mjs target/release
```

Keep the `--real` option for disposable GitHub runners. It removes app data. For distribution builds, see the [release guide](docs/RELEASE.md).

For dependencies, run `node packaging/licences.mjs`. Credit other people’s work and contribute only what you can share under the [Apache 2.0 license](LICENSE).

Please discuss the work respectfully and follow the [Code of Conduct](CODE_OF_CONDUCT.md). Use GitHub’s reporting tools for harassment.
