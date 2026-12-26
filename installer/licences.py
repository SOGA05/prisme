"""Rassemble les licences des dépendances livrées dans les exécutables (LICENCES-TIERCES.txt)."""
import json, pathlib, subprocess

root = pathlib.Path(__file__).resolve().parent.parent
meta = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", "x86_64-pc-windows-msvc"], cwd=root))
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
todo, used = [meta["resolve"]["root"]], set()
while todo:
    i = todo.pop()
    if i in used:
        continue
    used.add(i)
    todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
texts, heads = {}, []
for p in sorted((p for p in meta["packages"] if p["id"] in used and p["name"] != "prisme"), key=lambda p: p["name"]):
    who = f'{p["name"]} {p["version"]}'
    heads.append(f'{who}  ({p["license"] or "voir le texte"})  {p["repository"] or ""}')
    d = pathlib.Path(p["manifest_path"]).parent
    for f in sorted(d.rglob("*")):
        n = f.name.lower()
        if f.is_file() and f.suffix.lower() not in (".rs", ".toml", ".json") and n.startswith(("license", "licence", "copying", "notice", "ofl", "unlicense")):
            texts.setdefault(f.read_text("utf8", "replace").strip(), []).append(who)
out = ["Prisme utilise ces bibliothèques libres. Merci à leurs auteurs.", "", *heads]
for t, who in texts.items():
    out += ["", "=" * 78, ", ".join(dict.fromkeys(who)), "=" * 78, "", t]
(root / "LICENCES-TIERCES.txt").write_text("\n".join(out) + "\n", "utf8", newline="\n")
print(len(heads), "bibliothèques,", len(texts), "textes")
