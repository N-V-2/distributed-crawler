# distributed-crawler

A web crawler written in Rust that splits one crawl across several crawler processes (nodes). Given URL, it visits every page under that URL, and record the following:
  - Total number of unique files found
  - Total number of unique file extensions
  - Total number of files for each extension
  - Total number of words in all HTML files combined, excluding all HTML tags, attribute and comments.

It has three parts:

- **Redis** (runs in Docker): holds everything the nodes share.
- **`crawl node`**: a worker process. Start as many as you like, on one
  machine or several. Each one crawls up to 10 pages at the same time.
- **`crawl submit | status | stats`**: the command-line tool. It only
  talks to Redis, never to the nodes directly.

```
                 +---------+
  crawl submit ->|         |<- crawl node  (machine 1)
  crawl status ->|  Redis  |<- crawl node  (machine 1)
  crawl stats  ->|         |<- crawl node  (machine 2)
                 +---------+
```

The nodes never talk to each other. All coordination goes through Redis.

## Run it

You need Rust 1.88 or newer, Docker, and (for the tests) Python 3.

**1. Start Redis**

```bash
docker compose up -d
```

**2. Build and install the `crawl` command**

```bash
cargo install --path .
```

**3. Start the nodes**, one terminal each. 

```bash
crawl node                            # same machine as Redis
crawl node --redis redis://192.168.1.10:6379  # another machine (use Redis's IP)
crawl node -c 4                               # optional: 4 workers instead of 10
```

**4. Use the tool**

```bash
crawl submit https://example.org/docs/   # submits one or more URLS 
crawl status 1001                        # prints a snapshot of the job's progress
crawl status -f 1001                     # follows the job, printing updates as progress is made
crawl stats 1001                         # prints the job's webstats
```

Job ids are numbers that start at 1001. To start over, clear Redis:
`docker exec crawl-redis redis-cli FLUSHALL`. A finished job is never crawled
again until you do.


## How the nodes coordinate

**One shared work queue.** Every job has a list in Redis called the *frontier*.
It holds the URLs that are waiting to be fetched. A node takes the next URL
from it, fetches the page, and puts the new links it found back on the same list.
There are no rounds and no waiting: a node never waits for a slow page on another
node. The order of visiting does not change the result, because the set of
reachable pages is the same either way.

**Each page is fetched only once.** Every job also has a *visited set*. Before a
URL goes on the frontier, a node adds it to the set with `SADD`. `SADD` returns 1
only for the first node that adds the URL, and 0 for everyone else. Redis handles
one command at a time, so even if two nodes find the same link at the very same
moment, exactly one of them gets a 1 and enqueues it.

**Multi-step changes are atomic.** Some changes need several Redis commands in a row.
We write them as small Lua scripts. Redis runs a script from start to finish without
letting any other command in between. There are three:

- **submit**: creates the job and puts the start URL on the frontier.
- **pop**: takes one URL off the frontier and counts it as in flight.
- **finish**: reports a finished page (explained below).

**Several jobs at once.** All keys of a job start with `crawl:job:<id>:`, so jobs
do not touch each other's data. Workers go through the active jobs in turn, so one
big job cannot starve a small one.

**Parallel inside a node.** A node starts up to 10 worker tasks (tokio). Each
worker handles one page at a time, so a node never has more than 10 requests in
flight.

What is stored for each job:

| Key | Type | Content |
|---|---|---|
| `meta` | hash | start URL, base path, state (`running` or `done`) |
| `visited` | set | every URL that has been claimed |
| `frontier` | list | URLs waiting to be fetched |
| `c` | hash | counters: `pending`, `inflight`, `crawled`, `broken`, `files`, `words` |
| `exts` | hash | file extension -> number of files |

Two global keys: `crawl:jobs` (start URL -> job id, used to detect repeat submits)
and `crawl:active` (the jobs that are not done yet).

## How progress is tracked

Every node updates the job's counters in Redis. `crawl status` reads them, plus the
length of the frontier, in a single `MULTI/EXEC`, so the numbers in one line belong
together. `status -f` reads again every 500 ms.

| Shown as | Meaning |
|---|---|
| `crawled` | URLs that have been fully processed |
| `frontier` | URLs waiting in the queue |
| `in flight` | URLs being fetched right now |
| `files` | distinct files that exist (HTML, images, zips, ...) |
| `broken` | links that failed (404, 5xx after one retry, network error) |

`crawled` is a bit larger than `files`. It also counts broken links, and redirects
that ended on a URL another worker had already claimed. Those are processed but not
counted as a second file: `crawled = files + broken + redirect duplicates`.

## How the cluster knows a job is done

An empty frontier does **not** mean the job is finished. Node 1 may still be in the
middle of a page that is about to add three new links, while the frontier is empty
for a moment.

So we count something else: **`pending`**, the URLs that were put on the queue and
are not finished yet (waiting plus in flight). It starts at 1 for the start URL.
When a worker finishes a page it runs one script that does three things in one
atomic step:

1. adds the page's numbers (file, extension, words) to the totals,
2. `SADD`s each link on the page and pushes the new ones onto the frontier,
3. sets `pending = pending + (new links) - 1`.

When `pending` reaches 0, the same script marks the job `done`.

Example: the start page A links to B and C.

```
start                      pending = 1
finish A (adds B, C)       pending = 1 + 2 - 1 = 2
finish B (no new links)    pending = 2 - 1     = 1
finish C (no new links)    pending = 1 - 1     = 0   -> done
```

This is correct because a page's new links are added in the same step in which the
page itself is removed from the count. So `pending` cannot reach 0 while some node is
halfway through a page. `pending` is 0 only if nothing is waiting and nothing is in
flight.

Because each page adds its numbers in that same script, the totals are final at the
instant the job becomes `done`. `crawl stats` just reads them. No merge step or
restart is needed, and they stay in Redis until Redis is cleared. The totals are
sums over the set of pages, so they do not depend on how many nodes ran.

## Choices for corner cases

- **Same URL:** the `#fragment` is dropped. `.../index.html` is treated as `.../`.
  The query string (`?a=1`) is kept. Only `http` and `https` links are followed.
- **Base path:** a link is followed only if its URL starts with the base path. A
  redirect to a URL outside the base path counts as broken.
- **Links we follow:** `href` of `<a>` and `<link>`, and `src` of `<img>`,
  `<script>`, `<iframe>` and `<source>`.
- **A file exists** if the server answers 2xx (after at most 10 redirects). Anything
  else is broken. A network error or a 5xx answer is tried one more time first.
- **HEAD vs GET:** we send one GET per URL. If the answer is not HTML, we read only
  the headers and close the connection, so a big zip is not downloaded.
- **HTML or not:** decided by the `Content-Type` header, not by the URL.
- **Extension:** the part after the last dot in the last path segment, in lowercase.
  No extension (for example `/api/` or `/docs/intro`) counts as `html`.
- **Words:** only visible text, not tags, attributes, comments, or the content of
  `<script>`, `<style>` and `<template>`. The text is split on whitespace and
  lowercased, and a token counts if it starts with `a`-`z`. So `42` and `9lives` do
  not count, but `Ant` and `ant,` do.

## Limitations

- Crashing nodes or Redis are out of scope. If a node died in the middle of a page,
  `pending` would stay above 0 and the job would never finish.
- Submit the exact final URL. If a site redirects `http://` to `https://` (or adds
  `www.`), every page ends up outside the base path and counts as broken. Submit the
  `https://` URL then. A redirect that only adds a trailing slash is fine.
- If URL A redirects to B and B is also linked directly, B can be requested twice. It
  is still counted once.
- The same URL submitted in a different job is crawled again, because the
  de-duplication is per job.
- `robots.txt`, JavaScript and cancelling a job are not supported.
