// Benchmark reference app: the Dashboard screen from bench/WORKLOAD.md, in GPUI.
// A release build on Windows opens no console; the marker lines still reach a
// redirected standard output.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::f64::consts::PI;
use std::io::Write;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui::{
    App, Bounds, ClickEvent, Context, FontWeight, Render, Task, TitlebarOptions, Window,
    WindowBounds, WindowOptions, div, prelude::*, px, relative, rgb, size,
};
use gpui_platform::application;

const BG: u32 = 0xF4F5F7;
const TEXT: u32 = 0x1B1F24;
const ACCENT: u32 = 0x3B6FE0;
const TRACK: u32 = 0xDDE1E7;
const WHITE: u32 = 0xFFFFFF;

const FEED_LEN: usize = 12;
const SELF_PAUSE_AFTER: Duration = Duration::from_secs(30);

struct Bench {
    started: bool,
    // Some while running; the elapsed running time is `accumulated + run_start.elapsed()`.
    run_start: Option<Instant>,
    accumulated: Duration,
    events: u64,
    // (event number, unix seconds), newest first.
    feed: Vec<(u64, u64)>,
    meter: f32,
    peak_pct: u32,
    // Meter updates while running, across pauses.
    frames: u64,
    tasks: Vec<Task<()>>,
}

impl Bench {
    fn new() -> Self {
        Self {
            started: false,
            run_start: None,
            accumulated: Duration::ZERO,
            events: 0,
            feed: Vec::new(),
            meter: 0.5,
            peak_pct: 0,
            frames: 0,
            tasks: Vec::new(),
        }
    }

    fn running(&self) -> bool {
        self.run_start.is_some()
    }

    fn elapsed(&self) -> Duration {
        self.accumulated + self.run_start.map_or(Duration::ZERO, |s| s.elapsed())
    }

    fn pause(&mut self) {
        if let Some(start) = self.run_start.take() {
            self.accumulated += start.elapsed();
        }
    }

    fn resume(&mut self) {
        if self.run_start.is_none() {
            self.run_start = Some(Instant::now());
        }
    }

    fn toggle(&mut self) {
        if self.running() {
            self.pause();
        } else {
            self.resume();
        }
    }

    fn push_event(&mut self) {
        self.events += 1;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        self.feed.insert(0, (self.events, now));
        self.feed.truncate(FEED_LEN);
    }
}

// Wall-clock HH:MM:SS in UTC (no timezone crate is pulled in for the benchmark).
fn hms(unix_secs: u64) -> String {
    let s = unix_secs % 86_400;
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

fn stat_card(label: &'static str, value: String) -> impl IntoElement {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .gap_1()
        .p(px(12.))
        .rounded(px(8.))
        .bg(rgb(WHITE))
        .child(div().text_size(px(12.)).child(label))
        .child(
            div()
                .text_size(px(20.))
                .font_weight(FontWeight::BOLD)
                .child(value),
        )
}

impl Render for Bench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.started {
            self.started = true;
            self.run_start = Some(Instant::now());

            // Runs after this frame has been rendered: the first-frame marker.
            window.on_next_frame(|_, _| {
                println!("bench-ready");
                let _ = std::io::stdout().flush();
            });

            // One feed row per second while running.
            self.tasks.push(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_secs(1))
                        .await;
                    let alive = this
                        .update(cx, |bench, cx| {
                            if bench.running() {
                                bench.push_event();
                                cx.notify();
                            }
                        })
                        .is_ok();
                    if !alive {
                        break;
                    }
                }
            }));

            // The app pauses itself 30 s after the first frame.
            self.tasks.push(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SELF_PAUSE_AFTER).await;
                let _ = this.update(cx, |bench, cx| {
                    if bench.running() {
                        println!("bench-paused frames={}", bench.frames);
                        let _ = std::io::stdout().flush();
                        bench.pause();
                        cx.notify();
                    }
                });
            }));
        }

        // While running, the meter is recomputed on every frame.
        if self.running() {
            self.frames += 1;
            let t = self.elapsed().as_secs_f64();
            // 0.5 + 0.5 * sin(t * 2π / 2 s)
            self.meter = (0.5 + 0.5 * (t * PI).sin()) as f32;
            let pct = (self.meter * 100.0).round() as u32;
            self.peak_pct = self.peak_pct.max(pct);
            window.request_animation_frame();
        }

        let running = self.running();
        let uptime = self.elapsed().as_secs();
        let rate = if uptime == 0 {
            0.0
        } else {
            self.events as f64 / uptime as f64
        };
        let meter_pct = (self.meter * 100.0).round() as u32;

        let header = div()
            .flex()
            .flex_row()
            .justify_between()
            .items_center()
            .child(
                div()
                    .text_size(px(24.))
                    .font_weight(FontWeight::BOLD)
                    .child("Dashboard"),
            )
            .child(
                div()
                    .id("toggle")
                    .px(px(12.))
                    .py(px(6.))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(rgb(TRACK))
                    .bg(rgb(WHITE))
                    .cursor_pointer()
                    .child(if running { "Pause" } else { "Resume" })
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.toggle();
                        cx.notify();
                    })),
            );

        let cards = div()
            .flex()
            .flex_row()
            .gap_4()
            .child(stat_card("Events", self.events.to_string()))
            .child(stat_card("Rate", format!("{rate:.1}")))
            .child(stat_card("Peak", format!("{}%", self.peak_pct)))
            .child(stat_card("Uptime", format!("{uptime}s")));

        let meter = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .w_full()
                    .h(px(12.))
                    .rounded(px(6.))
                    .bg(rgb(TRACK))
                    .relative()
                    .overflow_hidden()
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .h_full()
                            .w(relative(self.meter))
                            .rounded(px(6.))
                            .bg(rgb(ACCENT)),
                    ),
            )
            .child(div().child(format!("{meter_pct}%")));

        let feed = div()
            .flex_1()
            .overflow_hidden()
            .flex()
            .flex_col()
            .gap(px(4.))
            .children(self.feed.iter().map(|(n, ts)| {
                div()
                    .w_full()
                    .p(px(8.))
                    .rounded(px(6.))
                    .bg(rgb(WHITE))
                    .text_size(px(14.))
                    .child(format!("Event {n} · {}", hms(*ts)))
            }));

        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_4()
            .p(px(24.))
            .bg(rgb(BG))
            .text_color(rgb(TEXT))
            .child(header)
            .child(cards)
            .child(meter)
            .child(feed)
    }
}

fn main() {
    application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(800.), px(600.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Bench".into()),
                    ..Default::default()
                }),
                is_resizable: false,
                ..Default::default()
            },
            |_, cx| cx.new(|_| Bench::new()),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
