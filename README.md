# distributed-crawler

A distributed web crawler built with Rust and Tokio. Run one or more `crawl node` worker processes, coordinate them through Redis, and collect file, extension, and HTML word counts for each crawl.

- Cluster-wide URL deduplication within each job.
- Several jobs at once, with at most **10 HTTP requests in flight per node** across all jobs.
- Live progress and final results, readable from any machine that can reach the same Redis.

The nodes never talk to each other, and the CLI never talks to the nodes. All coordination goes through Redis.

## Quick start

Requires **Rust 1.88 or newer** (edition 2024) and Docker. Python 3 is needed only for the test sites. Only Redis runs in Docker; nodes run on the host.

### 1. Start Redis

```sh
docker compose up -d
```

This starts `redis:7` in a container named `crawl-redis`, listening on port 6379.

### 2. Build and install

```sh
cargo install --path .
```

This puts the `crawl` binary in `~/.cargo/bin`. To skip installing, use `cargo build --release` and run `target/release/crawl` instead.

### 3. Launch N nodes

Run this in **N separate terminals**, where N ≥ 1:

```sh
crawl node
```

Nodes run until they are killed and pick up new jobs as they are submitted. There is no leader.

### 4. Submit and inspect a crawl

```sh
crawl submit https://books.toscrape.com/
# job 1001  https://books.toscrape.com/

crawl status -f 1001
crawl stats 1001
```

Use the ID printed by `submit`. Submission returns immediately; `status -f` prints a new line whenever progress changes (checked every 500 ms) and exits when the job is done. Public sites can change or fail; crawl only sites you are allowed to crawl.

### 5. Shut down

Stop each node with **Ctrl-C** once `crawl status` shows its jobs as `done`. There is no graceful shutdown: a node killed in the middle of a page leaves that job unfinished forever (see [Limits and failures](#limits-and-failures)). Results stay readable as long as Redis is running.

```sh
docker exec crawl-redis redis-cli FLUSHALL   # delete all jobs and results
docker compose down                          # stop and remove Redis
```

**Both commands destroy all jobs and results.**

## Multiple machines

Build the binary on every machine. Start Redis on one host, then point the other nodes at that host's address:

```sh
crawl node --redis redis://192.168.1.10:6379
```

Replace the example IP with the Redis host's actual address. Docker is needed only on the Redis host. `submit`, `status`, and `stats` can be run from any machine that can reach Redis, using the same `--redis` flag or the `REDIS_URL` environment variable.

Every node must also be able to reach the target website. A site served on `localhost` is only reachable by nodes on that machine; submit it by its LAN address instead.

**Redis has no password and runs with protected mode off** (see `docker-compose.yml`), so anyone who can reach port 6379 can read or change all data. Use it only on a trusted LAN or private VPN, and never expose the port publicly.

## Commands

| Command                | Purpose                                                                                       |
| ---------------------- | --------------------------------------------------------------------------------------------- |
| `node`                 | Run a worker until killed. `-c, --concurrency <n>` sets the number of workers (1–10, default 10). |
| `submit <url>...`      | Submit one job per URL. A URL already submitted returns the existing job ID, even if it is done. |
| `status <job>`         | Print one progress snapshot.                                                                  |
| `status -f <job>`      | Follow progress until the job is done; Ctrl-C stops following, not the job.                   |
| `stats <job>`          | Print the final file, extension, and word counts. Exits with status 1 if the job is not done. |

Job IDs are hexadecimal and start at `1001` (`1001`, `1002`, … `1009`, `100a`, …). See `crawl --help` or `crawl <command> --help` for options.

Example output:

```
$ crawl status 1001
crawled 14      frontier 23      in flight 10  files 13      broken 1     running

$ crawl stats 1001
files: 5  extensions: 2  words: 28
  html 3   png 2
```

`stats` lists extensions by count, highest first, then by name.

## Configuration

| Flag                    | Environment variable | Default                  |
| ----------------------- | -------------------- | ------------------------ |
| `--redis`               | `REDIS_URL`          | `redis://127.0.0.1:6379` |
| `node -c/--concurrency` | —                    | `10` (clamped to 1–10)   |

A flag takes precedence over the environment variable. `--redis` works with every command. The following are fixed in the code:

| Setting                         | Value           |
| ------------------------------- | --------------- |
| HTTP request timeout            | 10 s            |
| Redirects followed per request  | up to 10        |
| Retry delay (one retry)         | 300 ms          |
| Idle worker poll interval       | 200 ms          |
| `status -f` refresh interval    | 500 ms          |
| User-Agent                      | `MyCrawler/1.0` |

## How coordination works

Each job has its own keys in Redis, all starting with `crawl:job:<id>:`, so jobs never touch each other's data.

| Key        | Type | Content                                                                 |
| ---------- | ---- | ----------------------------------------------------------------------- |
| `meta`     | hash | start URL, base, state (`running` or `done`)                            |
| `visited`  | set  | every URL that has been claimed                                         |
| `frontier` | list | URLs waiting to be fetched                                              |
| `c`        | hash | counters: `pending`, `inflight`, `crawled`, `broken`, `files`, `words`  |
| `exts`     | hash | file extension → number of files                                        |

Three global keys: `crawl:jobs` (start URL → job ID, to detect repeat submits), `crawl:job_seq` (ID counter), and `crawl:active` (jobs that are not done yet).

Each node runs up to 10 Tokio worker tasks. A worker handles one page at a time, so a node never has more than 10 requests in flight. Workers take turns across the active jobs, so one large job cannot starve a small one.

Redis Lua scripts make each state change atomic:

1. **Submit:** return the existing ID if the canonical URL was submitted before; otherwise create the job, mark the start URL as visited, put it on the frontier, and set `pending = 1`.
2. **Pop:** take one URL off the frontier and count it as in flight.
3. **Finish:** add the page's numbers (file, extension, words) to the totals, `SADD` each link on the page to `visited` and push only the new ones onto the frontier, then set `pending = pending + new links − 1`. When `pending` reaches 0, mark the job `done`.

`SADD` returns 1 only for the first caller, so each URL is put on the frontier once, even when two nodes find it at the same moment.

**An empty frontier does not mean the job is done.** A node may be in the middle of a page that is about to add new links. `pending` counts URLs that are waiting *or* in flight, and a page's new links are added in the same atomic step that removes the page itself, so `pending` reaches 0 only when nothing is queued and nothing is being fetched. Example, where page A links to B and C:

```
submit                     pending = 1
finish A (adds B, C)       pending = 1 + 2 - 1 = 2
finish B (no new links)    pending = 2 - 1     = 1
finish C (no new links)    pending = 1 - 1     = 0   -> done
```

Because every page adds its numbers in that same script, the totals are final the instant the job becomes `done`, and `stats` just reads them. They stay in Redis until it is flushed. The totals are sums over the set of pages, so they are the same for one node or many crawling the same unchanged site.

Progress is read in one `MULTI/EXEC`, so the numbers in one line belong together:

| Shown as    | Meaning                                                            |
| ----------- | ------------------------------------------------------------------ |
| `crawled`   | URLs that have been fully processed                                |
| `frontier`  | URLs waiting in the queue                                          |
| `in flight` | URLs being fetched right now                                       |
| `files`     | distinct files found (HTML, images, archives, …)                   |
| `broken`    | URLs that failed (4xx, 5xx, network error, redirect out of scope)  |

`crawled = files + broken + redirect duplicates` (redirects that ended on a URL that had already been claimed).

## Crawl and counting rules

- **Scope:** the submitted URL, after canonicalization, is the base. A URL is followed only if its string starts with the base, so scheme and host must match. Use a trailing slash for a directory boundary: `/docs/` excludes `/docs-extra`, while `/docs` does not.
- **Identity:** the `#fragment` is dropped, and a path ending in `/index.html` is treated as the directory (`/docs/index.html` → `/docs/`). Host case, default ports, and dot segments are normalized by the URL parser. The query string is kept. Only `http` and `https` URLs are followed.
- **Discovery:** `href` of `<a>` and `<link>`, and `src` of `<img>`, `<script>`, `<iframe>`, and `<source>`, resolved against the page's final URL. `srcset`, `<base href>`, and URLs inside CSS or JavaScript are not followed.
- **Files:** one GET per URL; there is no HEAD request. A URL is a file if the server answers 2xx. Each file counts once per job. Anything else is broken; a network error or 5xx is retried once first.
- **Redirects:** followed automatically, up to 10. The final URL must be inside the base, otherwise the URL counts as broken. If the final URL was already claimed, the page is processed but not counted as a second file. If A redirects to B and B is also linked directly, B can be requested twice but is still counted once.
- **HTML:** decided by the `Content-Type` header (`text/html` or `application/xhtml`), not by the extension. Only HTML bodies are downloaded; for other files the connection is closed after the headers, so a large archive is not downloaded.
- **Words:** visible text only, including `<title>`; tags, attributes, comments, and the contents of `<script>`, `<style>`, and `<template>` are excluded. Text is split on whitespace and lowercased, and a token counts if it starts with ASCII `a`–`z`. So `Ant` and `ant,` count; `42` and `9lives` do not. Repeated words count repeatedly.
- **Extensions:** the part after the last dot in the last path segment of the final URL, lowercased; the query is ignored. `jpg` and `jpeg` are different. A path with no extension (`/api/`, `/docs/intro`) counts as `html`.

## Limits and failures

- **No crash recovery.** If a node dies, or is stopped with Ctrl-C, while it has pages in flight, those pages are never finished, `pending` stays above 0, and the job never becomes `done`. The same happens if Redis returns an error in the middle of a page. Losing Redis loses everything.
- **Submit the final URL.** If a site redirects `http://` to `https://` or adds `www.`, every page ends up outside the base and counts as broken; submit the `https://` URL instead. A redirect that only adds a trailing slash is fine.
- **Jobs are never re-crawled.** Submitting the same URL again returns the existing job, even after it is done. To crawl it again, flush Redis. Deduplication is per job, so a URL that appears in two different jobs is crawled by both.
- **No politeness.** There is no `robots.txt` handling, delay between requests, or page size limit, and the per-node request cap is not a per-site rate limit. Use a narrow base on sites you are allowed to crawl.
- **Not supported:** JavaScript rendering, cancelling a job, Redis passwords or TLS.

## Development

```sh
cargo fmt --check
cargo clippy --all-targets
cargo test
cargo build
```

`cargo test` runs the unit tests for URL canonicalization, extensions, link extraction, and word counting.

### Test sites

`test/` holds a tiny site with a known answer (`scripts/make_site.sh` writes the same site to `./site` and prints the expected result):

```sh
cd test && python3 -m http.server 8000
```

```sh
crawl submit http://localhost:8000/
crawl stats 1001
# files: 5  extensions: 2  words: 28
#   html 3   png 2
```

For a larger crawl, generate a 300-page site with broken and out-of-scope links, and serve it with a delay so several nodes have work to share:

```sh
python3 scripts/make_big_site.py 300 bigsite     # prints the expected stats
cd bigsite && python3 ../scripts/slow_server.py 0.15
```

The generator uses a fixed seed, so it writes the same site every time. Both servers listen on port 8000, and submitting `http://localhost:8000/` again returns the earlier job; flush Redis between runs or submit `http://127.0.0.1:8000/` instead.
