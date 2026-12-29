"""Lists interface strings of OpenChuckCAM that overlay/czech.tsv does not hold.

Usage: python missing.py PATH_TO_OPENCHUCKCAM_CHECKOUT
The list is a starting point for translation and holds some strings that are
never shown to the user.
"""

import pathlib
import re
import sys

TOKEN = re.compile(
    r'//[^\n]*|/\*.*?\*/|r(#*)"(.*?)"\1|b?"((?:\\.|[^"\\])*)"|\'(?:\\.|[^\'\\])\'',
    re.S,
)
CRATES = "types path post gcode geom import sim project app".split()

here = pathlib.Path(__file__).resolve().parent.parent
root = pathlib.Path(sys.argv[1])
known = {
    line.split("\t")[0]
    for line in (here / "overlay" / "czech.tsv").read_text(encoding="utf-8").split("\n")
}
found = {}
for folder in ["apps/openchuck-ui/src", *(f"crates/openchuck-{c}/src" for c in CRATES)]:
    for path in sorted((root / folder).rglob("*.rs")):
        name = path.relative_to(root).as_posix()
        if re.search(r"(^|/)(tests?|testing|bench)(/|\.rs)|_tests?\.rs", name):
            continue
        text = path.read_text(encoding="utf-8")
        tests = re.search(r"#\[cfg\(test\)\]\s*(pub(\(\w+\))?\s+)?mod\s+\w+\s*\{", text)
        if tests:
            text = text[: tests.start()]
        for match in TOKEN.finditer(text):
            value = match.group(3) if match.group(3) is not None else match.group(2)
            if value is None or not re.search("[A-Za-z]{2}", value):
                continue
            if match.group(3) is not None:
                value = re.sub(r"\\\n\s*", "", value).replace('\\"', '"')
            if not (re.match("[A-Z]", value) or " " in value.strip()):
                continue
            if value not in known:
                found.setdefault(value.replace("\n", "\\n").replace("\t", " "), name)
sys.stdout.reconfigure(encoding="utf-8")
for value, name in found.items():
    print(f"{value}\t# {name}")
