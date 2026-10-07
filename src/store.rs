use anyhow::Result;
use redis::{Script, aio::MultiplexedConnection};
use std::collections::HashMap;
use std::sync::LazyLock;
pub type Con = MultiplexedConnection;
const JOBS: &str = "crawl:jobs";
const SEQ: &str = "crawl:job_seq";
const ACTIVE: &str = "crawl:active";
const PREFIX: &str = "crawl:job:";

pub struct Keys(String);
impl Keys {
    pub fn new(id: &str) -> Self {
        Keys(format!("{PREFIX}{id}:"))
    }
    fn k(&self, name: &str) -> String {
        format!("{}{}", self.0, name)
    }
    pub fn meta(&self) -> String {
        self.k("meta")
    }
    pub fn visited(&self) -> String {
        self.k("visited")
    }
    pub fn frontier(&self) -> String {
        self.k("frontier")
    }
    pub fn counters(&self) -> String {
        self.k("c")
    }
    pub fn exts(&self) -> String {
        self.k("exts")
    }
}
static SUBMIT: LazyLock<Script> = LazyLock::new(|| {
    Script::new(
        r#"
local existing = redis.call('HGET', KEYS[1], ARGV[1])
if existing then return {existing, 0} end
local id = string.format('%x', 4096 + redis.call('INCR', KEYS[2]))
redis.call('HSET', KEYS[1], ARGV[1], id)
local p = ARGV[2] .. id
redis.call('HSET', p .. ':meta', 'url', ARGV[1], 'base', ARGV[1], 'state', 'running')
redis.call('SADD', p .. ':visited', ARGV[1])
redis.call('HSET', p .. ':c', 'pending', 1, 'inflight', 0, 'crawled', 0, 'broken', 0, 'files', 0, 'words', 0)
redis.call('LPUSH', p .. ':frontier', ARGV[1])
redis.call('SADD', KEYS[3], id)
return {id, 1}
"#,
    )
});

static POP: LazyLock<Script> = LazyLock::new(|| {
    Script::new(
        r#"
local u = redis.call('RPOP', KEYS[1])
if u then redis.call('HINCRBY', KEYS[2], 'inflight', 1) end
return u
"#,
    )
});

static FINISH: LazyLock<Script> = LazyLock::new(|| {
    Script::new(
        r#"
local c = KEYS[3]
local kind = ARGV[2]
if kind == 'file' then
  redis.call('HINCRBY', c, 'files', 1)
  redis.call('HINCRBY', KEYS[4], ARGV[3], 1)
  redis.call('HINCRBY', c, 'words', ARGV[4])
elseif kind == 'broken' then
  redis.call('HINCRBY', c, 'broken', 1)
end
local added = 0
for i = 5, #ARGV do
  if redis.call('SADD', KEYS[1], ARGV[i]) == 1 then
    redis.call('LPUSH', KEYS[2], ARGV[i])
    added = added + 1
  end
end
redis.call('HINCRBY', c, 'inflight', -1)
redis.call('HINCRBY', c, 'crawled', 1)
local pending = redis.call('HINCRBY', c, 'pending', added - 1)
if pending == 0 then
  redis.call('HSET', KEYS[5], 'state', 'done')
  redis.call('SREM', KEYS[6], ARGV[1])
end
return pending
"#,
    )
});

pub async fn connect(url: &str) -> Result<Con> {
    let client = redis::Client::open(url)?;
    Ok(client.get_multiplexed_async_connection().await?)
}

pub async fn submit(con: &mut Con, url: &str) -> Result<(String, bool)> {
    let mut inv = SUBMIT.prepare_invoke();
    inv.key(JOBS).key(SEQ).key(ACTIVE).arg(url).arg(PREFIX);
    let (id, created): (String, i64) = inv.invoke_async(con).await?;
    Ok((id, created == 1))
}

pub async fn next_work(con: &mut Con, rr: &mut usize) -> Result<Option<(String, String)>> {
    let mut ids: Vec<String> = redis::cmd("SMEMBERS").arg(ACTIVE).query_async(con).await?;
    ids.sort();
    let n = ids.len();
    for k in 0..n {
        let id = &ids[(*rr + k) % n];
        let keys = Keys::new(id);
        let mut inv = POP.prepare_invoke();
        inv.key(keys.frontier()).key(keys.counters());
        let url: Option<String> = inv.invoke_async(con).await?;
        if let Some(u) = url {
            *rr = *rr + k + 1;
            return Ok(Some((id.clone(), u)));
        }
    }
    Ok(None)
}

pub async fn base(con: &mut Con, job: &str) -> Result<String> {
    let b: String = redis::cmd("HGET")
        .arg(Keys::new(job).meta())
        .arg("base")
        .query_async(con)
        .await?;
    Ok(b)
}

pub async fn claim(con: &mut Con, job: &str, url: &str) -> Result<bool> {
    let n: i64 = redis::cmd("SADD")
        .arg(Keys::new(job).visited())
        .arg(url)
        .query_async(con)
        .await?;
    Ok(n == 1)
}

pub async fn finish(
    con: &mut Con,
    job: &str,
    kind: &str,
    ext: &str,
    words: u64,
    children: &[String],
) -> Result<i64> {
    let k = Keys::new(job);
    let mut inv = FINISH.prepare_invoke();
    inv.key(k.visited())
        .key(k.frontier())
        .key(k.counters())
        .key(k.exts())
        .key(k.meta())
        .key(ACTIVE)
        .arg(job)
        .arg(kind)
        .arg(ext)
        .arg(words);
    for c in children {
        inv.arg(c.as_str());
    }
    let pending: i64 = inv.invoke_async(con).await?;
    Ok(pending)
}

pub struct Progress {
    pub url: String,
    pub done: bool,
    pub crawled: i64,
    pub frontier: i64,
    pub inflight: i64,
    pub files: i64,
    pub broken: i64,
}

pub async fn progress(con: &mut Con, job: &str) -> Result<Option<Progress>> {
    let k = Keys::new(job);
    let (meta, c, frontier): (HashMap<String, String>, HashMap<String, i64>, i64) = redis::pipe()
        .atomic()
        .cmd("HGETALL")
        .arg(k.meta())
        .cmd("HGETALL")
        .arg(k.counters())
        .cmd("LLEN")
        .arg(k.frontier())
        .query_async(con)
        .await?;
    if meta.is_empty() {
        return Ok(None);
    }
    let g = |name: &str| c.get(name).copied().unwrap_or(0);
    Ok(Some(Progress {
        url: meta.get("url").cloned().unwrap_or_default(),
        done: meta.get("state").is_some_and(|s| s == "done"),
        crawled: g("crawled"),
        frontier,
        inflight: g("inflight"),
        files: g("files"),
        broken: g("broken"),
    }))
}

pub struct WebStats {
    pub num_files: usize,
    pub num_exts: usize,
    pub ext_counts: HashMap<String, usize>,
    pub total_word_count: u64,
}

pub async fn stats(con: &mut Con, job: &str) -> Result<WebStats> {
    let k = Keys::new(job);
    let (c, ext_counts): (HashMap<String, i64>, HashMap<String, usize>) = redis::pipe()
        .atomic()
        .cmd("HGETALL")
        .arg(k.counters())
        .cmd("HGETALL")
        .arg(k.exts())
        .query_async(con)
        .await?;
    Ok(WebStats {
        num_files: c.get("files").copied().unwrap_or(0) as usize,
        num_exts: ext_counts.len(),
        total_word_count: c.get("words").copied().unwrap_or(0) as u64,
        ext_counts,
    })
}
