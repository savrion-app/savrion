# Puts a way to quit into the build of the long run only: when `quit-now` is in the data folder, Savrion does what Quit in the tray does.
from pathlib import Path
f = Path('apps/desktop/src/main.rs'); s = f.read_text(encoding='utf8'); at = '            update::begin(app.handle());\n'
if s.count(at) != 1: raise SystemExit('the place for Quit is not in main.rs')
f.write_bytes(s.replace(at, at + '''            {
                let (a, f) = (app.handle().clone(), data.join("quit-now"));
                std::thread::spawn(move || loop {
                    std::thread::sleep(std::time::Duration::from_secs(1));
                    if fs::remove_file(&f).is_ok() {
                        shell::act(&a, "quit|");
                    }
                });
            }
''').encode('utf8'))
