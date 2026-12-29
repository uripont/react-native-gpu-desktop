//! Downloads of http(s) images: a few worker threads, one download per
//! source however many views ask for it, and the downloaded files kept in
//! memory, so that `Image.prefetch`, `Image.getSize` and an image that
//! comes back on screen do not download twice. A source is its URI and
//! its request, so the same URI with other headers downloads again.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use crate::scene::ImageSource;

/// How many images download at once.
const WORKERS: usize = 6;

/// Downloaded files kept, the least recently used leaving first.
const CACHE_BYTES: usize = 64 * 1024 * 1024;

pub(crate) type Bytes = Arc<[u8]>;
type Done = Box<dyn FnOnce(Result<Bytes, String>) + Send>;

#[derive(Default)]
struct Downloads {
    queue: VecDeque<Arc<ImageSource>>,
    /// Who waits for each source, queued or under way.
    waiting: HashMap<Arc<ImageSource>, Vec<Done>>,
    workers: usize,
    cache: Cache,
}

fn downloads() -> MutexGuard<'static, Downloads> {
    static DOWNLOADS: LazyLock<Mutex<Downloads>> = LazyLock::new(Mutex::default);
    DOWNLOADS.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn is_remote(uri: &str) -> bool {
    let has = |scheme: &str| {
        uri.get(..scheme.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(scheme))
    };
    has("http://") || has("https://")
}

pub(crate) fn is_cached(source: &ImageSource) -> bool {
    downloads().cache.files.contains_key(source)
}

/// Get the file at `source`. `done` runs on a worker thread, or at once
/// when the file is at hand.
pub(crate) fn fetch(
    source: Arc<ImageSource>,
    done: impl FnOnce(Result<Bytes, String>) + Send + 'static,
) {
    let mut all = downloads();
    if let Some(bytes) = all.cache.get(&source) {
        drop(all);
        return done(Ok(bytes));
    }
    let waiting = all.waiting.entry(source.clone()).or_default();
    waiting.push(Box::new(done));
    if waiting.len() > 1 {
        return;
    }
    all.queue.push_back(source);
    if all.workers < WORKERS {
        all.workers += 1;
        std::thread::spawn(work);
    }
}

/// Download until nothing is queued.
fn work() {
    loop {
        let source = {
            let mut all = downloads();
            let Some(source) = all.queue.pop_front() else {
                all.workers -= 1;
                return;
            };
            source
        };
        let result = crate::native::http::download_image(&source).map(Bytes::from);
        let waiting = {
            let mut all = downloads();
            if let Ok(bytes) = &result {
                all.cache.insert(source.clone(), bytes.clone(), CACHE_BYTES);
            }
            all.waiting.remove(&source).unwrap_or_default()
        };
        for done in waiting {
            done(result.clone());
        }
    }
}

#[derive(Default)]
struct Cache {
    files: HashMap<Arc<ImageSource>, (u64, Bytes)>,
    /// Counts uses, to order them.
    clock: u64,
    size: usize,
}

impl Cache {
    fn get(&mut self, source: &ImageSource) -> Option<Bytes> {
        self.clock += 1;
        let (used, bytes) = self.files.get_mut(source)?;
        *used = self.clock;
        Some(bytes.clone())
    }

    fn insert(&mut self, source: Arc<ImageSource>, bytes: Bytes, budget: usize) {
        self.clock += 1;
        self.size += bytes.len();
        if let Some((_, old)) = self.files.insert(source, (self.clock, bytes)) {
            self.size -= old.len();
        }
        while self.size > budget {
            let oldest = self.files.iter().min_by_key(|(_, (used, _))| *used);
            let Some(oldest) = oldest.map(|(source, _)| source.clone()) else {
                break;
            };
            if let Some((_, old)) = self.files.remove(&oldest) {
                self.size -= old.len();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(uri: &str) -> ImageSource {
        ImageSource::plain(uri)
    }

    #[test]
    fn the_cache_drops_what_was_used_longest_ago() {
        let mut cache = Cache::default();
        let bytes = |n: usize| Bytes::from(vec![0; n]);
        let put =
            |cache: &mut Cache, uri: &str, n| cache.insert(Arc::new(plain(uri)), bytes(n), 10);
        put(&mut cache, "a", 4);
        put(&mut cache, "b", 4);
        assert!(cache.get(&plain("a")).is_some());
        put(&mut cache, "c", 4);
        assert!(cache.get(&plain("b")).is_none());
        assert!(cache.get(&plain("a")).is_some() && cache.get(&plain("c")).is_some());
        put(&mut cache, "a", 2);
        assert_eq!(cache.size, 6);
        put(&mut cache, "huge", 11);
        assert_eq!((cache.size, cache.files.len()), (0, 0));
    }

    #[test]
    fn one_uri_with_other_headers_is_another_download() {
        let mut cache = Cache::default();
        let mut as_user = plain("https://example.com/a.png");
        as_user
            .headers
            .push(("Authorization".into(), "Bearer x".into()));
        cache.insert(
            Arc::new(plain("https://example.com/a.png")),
            Bytes::from(vec![1]),
            10,
        );
        assert!(cache.get(&as_user).is_none());
        assert!(cache.get(&plain("https://example.com/a.png")).is_some());
    }
}
