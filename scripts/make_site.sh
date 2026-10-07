#!/usr/bin/env bash
# Creates a tiny test site in ./site and prints what the crawler should report.
set -e
mkdir -p site && cd site
cat > index.html <<'H'
<html><body>
<img src="logo.png">
<p>Welcome to the index page</p>
<a href="a.html">Page A</a>
<a href="b.html">Page B</a>
<a href="a.html#section">A with fragment</a>
<a href="nothere.html">broken</a>
<a href="https://example.org/">outside</a>
<a href="pic.png">image</a>
</body></html>
H
cat > a.html <<'H'
<html><body>
<p>This is page A</p>
<a href="b.html">Page B</a>
<a href="index.html">Home</a>
</body></html>
H
cat > b.html <<'H'
<html><body>
<p>This is page B</p>
<a href="a.html">Page A</a>
</body></html>
H
echo hi > pic.png
echo hi > logo.png
cat <<'T'
site/ created. Serve it with:   cd site && python3 -m http.server 8000
Expected result for  crawl submit http://localhost:8000/ :
  files: 5   extensions: 2   words: 28
    html 3   png 2
  (/, a.html, b.html, pic.png, logo.png.  nothere.html is broken, example.org is
   outside the base, a.html#section == a.html, index.html == /)
T
