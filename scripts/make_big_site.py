#!/usr/bin/env python3
import os, random, sys

n = int(sys.argv[1]) if len(sys.argv) > 1 else 300
out = sys.argv[2] if len(sys.argv) > 2 else "bigsite"
rnd = random.Random(42)  # fixed seed: same site every time
os.makedirs(out, exist_ok=True)

NIMG = 25
links, imgs, words = {}, {}, {}
for i in range(n):
    links[i] = [rnd.randrange(n) for _ in range(4)]
    imgs[i] = rnd.randrange(NIMG)
    words[i] = 3 + (i % 7)
for i in range(n):
    body = " ".join(f"word{'x' * (j % 3)}" for j in range(words[i]))
    anchors = "\n".join(
        f'<a href="p{t}.html#sec{j}">to {t}</a>' for j, t in enumerate(links[i])
    )
    words[i] += len(links[i])
    with open(f"{out}/p{i}.html", "w") as f:
        f.write(f"""<html><head><link href="style.css" rel="stylesheet"></head><body>
<p>{body} 12345</p>
{anchors}
<a href="p{links[i][0]}.html">again</a>
<img src="img{imgs[i]}.png">
<a href="missing{i % 5}.html">broken</a>
<a href="https://example.org/x{i}">outside</a>
</body></html>
""")
    words[i] += 3  # link texts: again, broken, outside

start = [0, 1, 2]
with open(f"{out}/index.html", "w") as f:
    f.write("<html><body><p>Big test site</p>\n" +
            "\n".join(f'<a href="p{t}.html">start {t}</a>' for t in start) +
            "\n</body></html>\n")
index_words = 3 + 3
for k in range(NIMG):
    open(f"{out}/img{k}.png", "w").write("png")
open(f"{out}/style.css", "w").write("body{}")

seen, todo = set(), list(start)
while todo:
    p = todo.pop()
    if p in seen:
        continue
    seen.add(p)
    todo.extend(links[p])
used_imgs = {imgs[p] for p in seen}
files = 1 + len(seen) + len(used_imgs) + 1
total_words = index_words + sum(words[p] for p in seen)
print(f"site written to ./{out}  ({n} pages, {len(seen)} reachable)")
print("EXPECTED  crawl stats:")
print(f"  files: {files}   extensions: 3   words: {total_words}")
print(f"  html {1 + len(seen)}   png {len(used_imgs)}   css 1")
