//! What an `<Image>` view is told about its source: `onLoadStart`, then
//! `onLoad` or `onError`, then `onLoadEnd`, once per source.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::{json, Value};

use super::Status;
use crate::scene::ImageSource;

/// A component event for the view `tag`.
pub struct ImageEvent {
    pub tag: i32,
    pub kind: &'static str,
    pub payload: Value,
}

#[derive(Clone, Copy, PartialEq)]
enum Told {
    Started,
    Loaded,
    Failed,
}

#[derive(Default)]
pub(super) struct LoadEvents {
    /// Per view, the source it was last told about and how far that
    /// source's story is.
    told: HashMap<i32, (Arc<ImageSource>, Told)>,
    queued: Vec<ImageEvent>,
}

impl LoadEvents {
    /// `src` was drawn, or would have been, for the view `tag`.
    pub(super) fn met(&mut self, tag: i32, src: &Arc<ImageSource>, status: &Status) {
        let told = self.told.get(&tag).filter(|(known, _)| known == src);
        let started = match (told.map(|(_, told)| *told), status) {
            (Some(Told::Started), Status::Loading)
            | (Some(Told::Failed), Status::Failed(_))
            | (Some(Told::Loaded), _) => return,
            (Some(Told::Started), _) => true,
            // A source that failed and is tried again starts over.
            (Some(Told::Failed) | None, _) => false,
        };
        let mut queue = |kind, payload| self.queued.push(ImageEvent { tag, kind, payload });
        if !started {
            queue("loadStart", json!({}));
        }
        let told = match status {
            Status::Loading => Told::Started,
            Status::Ready(width, height) => {
                // Whole pixels, as RN reports them; an SVG may be fractional.
                let (width, height) = (width.round() as u32, height.round() as u32);
                let source = json!({ "uri": src.uri, "width": width, "height": height });
                queue("load", json!({ "source": source }));
                Told::Loaded
            }
            Status::Failed(message) => {
                queue("error", json!({ "error": message }));
                Told::Failed
            }
        };
        if told != Told::Started {
            queue("loadEnd", json!({}));
        }
        self.told.insert(tag, (src.clone(), told));
    }

    /// The events since the last call. Views for which `mounted` is false
    /// are forgotten.
    pub(super) fn take(&mut self, mounted: impl Fn(i32) -> bool) -> Vec<ImageEvent> {
        if !self.queued.is_empty() {
            self.told.retain(|tag, _| mounted(*tag));
        }
        std::mem::take(&mut self.queued)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_source_is_reported_once_from_start_to_end() {
        let mut events = LoadEvents::default();
        let (a, b) = (
            Arc::new(ImageSource::plain("a")),
            Arc::new(ImageSource::plain("b")),
        );
        events.met(1, &a, &Status::Loading);
        events.met(1, &a, &Status::Loading);
        events.met(1, &a, &Status::Ready(3.0, 4.0));
        events.met(1, &a, &Status::Ready(3.0, 4.0));
        events.met(1, &b, &Status::Failed("gone"));
        let taken = events.take(|_| true);
        let kinds: Vec<_> = taken.iter().map(|e| e.kind).collect();
        assert_eq!(
            kinds,
            [
                "loadStart",
                "load",
                "loadEnd",
                "loadStart",
                "error",
                "loadEnd"
            ]
        );
        assert_eq!(taken[1].payload["source"]["height"], 4);
        assert_eq!(taken[4].payload["error"], "gone");
        assert!(events.take(|_| true).is_empty());
    }

    #[test]
    fn a_source_that_failed_and_then_loads_is_reported_again() {
        let mut events = LoadEvents::default();
        let src = Arc::new(ImageSource::plain("a"));
        events.met(1, &src, &Status::Failed("busy"));
        events.met(1, &src, &Status::Failed("busy"));
        assert_eq!(events.take(|_| true).len(), 3);
        events.met(1, &src, &Status::Loading);
        events.met(1, &src, &Status::Ready(1.0, 1.0));
        let kinds: Vec<_> = events.take(|_| true).iter().map(|e| e.kind).collect();
        assert_eq!(kinds, ["loadStart", "load", "loadEnd"]);
    }

    #[test]
    fn unmounted_views_are_forgotten() {
        let mut events = LoadEvents::default();
        events.met(
            1,
            &Arc::new(ImageSource::plain("a")),
            &Status::Ready(1.0, 1.0),
        );
        events.take(|_| false);
        assert!(events.told.is_empty());
    }
}
