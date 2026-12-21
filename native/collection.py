"""Prepare local test fixtures, then package the matching, visible renders."""
import csv, hashlib, sys, urllib.request, zipfile
from pathlib import Path

rev = "0180df21f5e0bd39b9060cc5de420ed2f1f9e509"
repo = "https://github.com/projectM-visualizer/presets-cream-of-the-crop"
cache = Path("target/projectm.zip")
if not cache.exists():
    urllib.request.urlretrieve(repo + "/archive/" + rev + ".zip", cache)
folder = Path("target/collection")
folder.mkdir(exist_ok=True)
archive = zipfile.ZipFile(cache)
root = "presets-cream-of-the-crop-" + rev + "/"
groups = {}
for file in archive.infolist():
    path = file.filename.removeprefix(root)
    if path.endswith(".milk") and file.file_size < 20000 and not path.startswith("!"):
        groups.setdefault(path.split("/")[0], []).append(path)
paths = [files[(2*i+1)*len(files)//32] for files in groups.values() for i in range(16)]
final = "--package" in sys.argv
dest = Path("../release/Mando-Play-Music-Native-0.9.1")
pack = Path(str(dest)+"-MilkDrop.zip") if final else folder/"sample.zip"
rows = []
if final:
    for i, path in enumerate(paths):
        runs = [("steady",30,folder/str(i)), ("pulsed",30,folder/"pulse"/str(i))]
        if i in (98,100):
            runs.extend(("extended",frame,folder/"extended"/f"{i}-{frame}") for frame in range(10,121,10))
        visible = False
        for signal, frame, stem in runs:
            output, reference, composite = (stem.with_suffix(ext).read_bytes() for ext in (".rgba",".ref",".composite"))
            if output != reference or len(output) != 320*180*4:
                raise ValueError(f"Reference mismatch in {stem}")
            colors = len(set(zip(output[::4],output[1::4],output[2::4])))
            visible |= colors > 1
            stage = "composite" if output == composite else "feedback"
            hashes = [hashlib.sha256(data).hexdigest() for data in (output,reference,composite)]
            rows.append([i,path,signal,frame,colors,stage,*hashes])
        if not visible:
            raise ValueError(f"No spatial variation in {path}")
    with open(str(dest)+"-Imports.csv","w",encoding="utf-8-sig",newline="") as f:
        writer=csv.writer(f)
        writer.writerow(["Index","Source","Signal","Frame","RGB colors","Displayed stage","WebView2 SHA256","Edge stage SHA256","Edge composite SHA256"])
        writer.writerows(rows)
    print("Distinct presets using feedback", sorted({row[0] for row in rows if row[5]=="feedback"}))
    print("Distinct presets with visible composites",len({row[0] for row in rows if row[5]=="composite" and row[4]>1}))

with zipfile.ZipFile(pack, "w", zipfile.ZIP_DEFLATED) as out:
    out.writestr("LICENSE.md", archive.read(root+"LICENSE.md"))
    for i, path in enumerate(paths):
        out.writestr(f"{i:03} "+path.split("/")[-1], archive.read(root+path))
    out.writestr("Sources.txt",repo+"/tree/"+rev+"\n"+"\n".join(paths))
print(len(paths), pack)
