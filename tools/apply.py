"""Adds the Czech translation to a checkout of OpenChuckCAM."""

import pathlib
import re
import shutil
import subprocess
import sys

here = pathlib.Path(__file__).resolve().parent.parent
up = pathlib.Path(sys.argv[1]).resolve()


def edit(path, old, new):
    text = path.read_text(encoding="utf-8")
    if old not in text:
        sys.exit(f"{path}: expected text not found: {old!r}")
    path.write_text(text.replace(old, new, 1), encoding="utf-8", newline="\n")


subprocess.run(["cargo", "fetch"], cwd=up, check=True)
lock = (up / "Cargo.lock").read_text(encoding="utf-8")
home = pathlib.Path.home() / ".cargo" / "registry" / "src"
patch = "\n[patch.crates-io]\n"
for name in ("epaint", "egui"):
    version = re.search(f'name = "{name}"\nversion = "([^"]+)"', lock).group(1)
    source = next(home.glob(f"*/{name}-{version}"))
    target = up / "vendor" / f"{name}-{version}"
    shutil.copytree(source, target)
    subprocess.run(
        ["git", "apply", "--ignore-whitespace", "-p1",
         f"--directory=vendor/{name}-{version}", str(here / "patches" / f"{name}.diff")],
        cwd=up, check=True,
    )
    if not (target / "src").is_dir():
        sys.exit(f"{name}: vendored copy is missing")
    patch += f'{name} = {{ path = "vendor/{name}-{version}" }}\n'

edit(up / "Cargo.toml", 'exclude = ["fuzz"]', 'exclude = ["fuzz", "vendor"]')
with open(up / "Cargo.toml", "a", encoding="utf-8", newline="\n") as manifest:
    manifest.write(patch)

src = up / "apps" / "openchuck-ui" / "src"
for name in ("czech.rs", "czech.tsv"):
    shutil.copy(here / "overlay" / name, src / name)
edit(src / "main.rs", "mod about;", "mod czech;\nmod about;")
edit(src / "main.rs", "fn main() -> ExitCode {\n", "fn main() -> ExitCode {\n    czech::install();\n")
print("Czech translation applied")

# Kapsování: jen dvě položky v menu File, které spustí samostatné soubory vedle programu.
# Když se menu v nové verzi změní, čeština se sestaví dál a jen chybí tlačítka.
frame = src / "shell" / "frame.rs"
anchor = """                ui.separator();
                if ui.button("Settings…").clicked() {"""
menu = (here / "overlay" / "kapsy_menu.rs").read_text(encoding="utf-8")
if frame.is_file() and anchor in frame.read_text(encoding="utf-8"):
    edit(frame, anchor, menu + anchor)
    print("Pocket menu added")
else:
    print("::warning::Pocket menu not added: the File menu changed (see docs/kapsovani.md)")
