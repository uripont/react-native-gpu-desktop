//! The shell's command line: options, their validation and the usage text.

use crate::input::KeyInput;

pub(crate) const USAGE: &str = "\
usage: shell [app-fabric.hbc] [--screenshot out.png [--size WxH] [--scale N] [step]...]

  app-fabric.hbc   Hermes bytecode bundle (default: Resources/app-fabric.hbc
                   next to the executable)
  --screenshot P   render one frame headless to the PNG at P instead of
                   opening a window
  --size WxH       logical size in px (default 1024x720)
  --scale N        device pixel ratio (default 2)
  --url URL        the link that opened the app, which it gets from
                   Linking.getInitialURL. What follows it is ignored
  -h, --help       print this help

What the app goes through before the screenshot, in the order given:
  --click x,y          click at logical px (x, y)
  --hover x,y          move the pointer to (x, y)
  --hold x,y,ms        press at (x, y) and release that much later
  --drag x,y,x2,y2     press at (x, y) and release at (x2, y2)
  --key KEY            press a key by its W3C name: a, Enter, Shift+Tab
  --wait MS            let it run for this many milliseconds";

/// Something the app goes through before a screenshot.
#[derive(Debug, PartialEq)]
pub(crate) enum Step {
    Click([f32; 2]),
    Hover([f32; 2]),
    Hold([f32; 2], u64),
    Drag([f32; 2], [f32; 2]),
    Key(String),
    Wait(u64),
}

#[derive(Debug, PartialEq)]
pub(crate) struct Args {
    /// The bundle path, when one was given.
    pub(crate) input_path: Option<String>,
    pub(crate) screenshot: Option<String>,
    pub(crate) size: (u32, u32),
    pub(crate) scale: f32,
    pub(crate) steps: Vec<Step>,
    pub(crate) url: Option<String>,
    pub(crate) help: bool,
}

impl Default for Args {
    fn default() -> Self {
        Args {
            input_path: None,
            screenshot: None,
            size: (1024, 720),
            scale: 2.0,
            steps: Vec::new(),
            url: None,
            help: false,
        }
    }
}

/// `WxH` with both sides positive integers.
fn parse_size(s: &str) -> Result<(u32, u32), String> {
    let bad = || format!("bad --size {s:?}: expected WxH such as 1024x720");
    let (w, h) = s.split_once('x').ok_or_else(bad)?;
    match (w.parse::<u32>(), h.parse::<u32>()) {
        (Ok(w), Ok(h)) if w > 0 && h > 0 => Ok((w, h)),
        _ => Err(bad()),
    }
}

/// A positive, finite device pixel ratio.
fn parse_scale(s: &str) -> Result<f32, String> {
    match s.parse::<f32>() {
        Ok(v) if v.is_finite() && v > 0.0 => Ok(v),
        _ => Err(format!("bad --scale {s:?}: expected a positive number")),
    }
}

/// `N` finite numbers with commas between them.
fn parse_numbers<const N: usize>(s: &str) -> Option<[f32; N]> {
    let numbers = s.split(',').map(|n| n.parse::<f32>().ok());
    let numbers: Vec<f32> = numbers.collect::<Option<_>>()?;
    let finite = numbers.iter().all(|n| n.is_finite());
    finite.then(|| numbers.try_into().ok()).flatten()
}

fn parse_click(s: &str) -> Result<Step, String> {
    parse_numbers(s)
        .map(Step::Click)
        .ok_or_else(|| format!("bad --click {s:?}: expected x,y such as 120,80"))
}

fn parse_hover(s: &str) -> Result<Step, String> {
    parse_numbers(s)
        .map(Step::Hover)
        .ok_or_else(|| format!("bad --hover {s:?}: expected x,y such as 120,80"))
}

fn parse_hold(s: &str) -> Result<Step, String> {
    parse_numbers(s)
        .map(|[x, y, ms]| Step::Hold([x, y], ms as u64))
        .ok_or_else(|| format!("bad --hold {s:?}: expected x,y,ms such as 120,80,600"))
}

fn parse_drag(s: &str) -> Result<Step, String> {
    parse_numbers(s)
        .map(|[x, y, x2, y2]| Step::Drag([x, y], [x2, y2]))
        .ok_or_else(|| format!("bad --drag {s:?}: expected x,y,x2,y2 such as 120,80,200,80"))
}

fn parse_key(s: &str) -> Result<Step, String> {
    KeyInput::named(s)
        .map(|_| Step::Key(s.into()))
        .ok_or_else(|| format!("bad --key {s:?}: expected a key such as a, Enter or Shift+Tab"))
}

fn parse_wait(s: &str) -> Result<Step, String> {
    s.parse()
        .map(Step::Wait)
        .map_err(|_| format!("bad --wait {s:?}: expected milliseconds such as 500"))
}

/// Parses the arguments after the program name. The one that is not an
/// option is the bundle path. Unknown options are skipped with a warning:
/// they may be an embedding application's own.
pub(crate) fn parse(args: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let mut parsed = Args::default();
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        let mut value = |flag: &str| it.next().ok_or_else(|| format!("{flag} needs a value"));
        match a.as_str() {
            "-h" | "--help" => parsed.help = true,
            "--screenshot" => parsed.screenshot = Some(value("--screenshot")?),
            "--size" => parsed.size = parse_size(&value("--size")?)?,
            "--scale" => parsed.scale = parse_scale(&value("--scale")?)?,
            "--click" => parsed.steps.push(parse_click(&value("--click")?)?),
            "--hover" => parsed.steps.push(parse_hover(&value("--hover")?)?),
            "--hold" => parsed.steps.push(parse_hold(&value("--hold")?)?),
            "--drag" => parsed.steps.push(parse_drag(&value("--drag")?)?),
            "--key" => parsed.steps.push(parse_key(&value("--key")?)?),
            "--wait" => parsed.steps.push(parse_wait(&value("--wait")?)?),
            // The rest came with a link, perhaps from a page that tries to
            // pass options. Without one, the app was started as usual.
            "--url" => {
                parsed.url = it.next().filter(|url| !url.is_empty());
                break;
            }
            option if option.starts_with('-') => log::warn!("ignoring unknown option {option}"),
            path => {
                if let Some(first) = parsed.input_path.replace(path.to_string()) {
                    return Err(format!("two bundles given: {first} and {path}"));
                }
            }
        }
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Args, String> {
        super::parse(args.iter().map(|s| s.to_string()))
    }

    #[test]
    fn no_arguments_gives_defaults() {
        assert_eq!(parse(&[]).unwrap(), Args::default());
        let d = Args::default();
        assert_eq!((d.size, d.scale), ((1024, 720), 2.0));
    }

    #[test]
    fn parses_a_full_screenshot_command() {
        let a = parse(&[
            "app.hbc",
            "--screenshot",
            "out.png",
            "--size",
            "800x600",
            "--scale",
            "1.5",
            "--click",
            "10,20.5",
            "--wait",
            "300",
            "--drag",
            "1,2,3,4",
            "--hover",
            "5,6",
            "--hold",
            "7,8,600",
        ])
        .unwrap();
        assert_eq!(a.input_path.as_deref(), Some("app.hbc"));
        assert_eq!(a.screenshot.as_deref(), Some("out.png"));
        assert_eq!(a.size, (800, 600));
        assert_eq!(a.scale, 1.5);
        assert_eq!(
            a.steps,
            [
                Step::Click([10.0, 20.5]),
                Step::Wait(300),
                Step::Drag([1.0, 2.0], [3.0, 4.0]),
                Step::Hover([5.0, 6.0]),
                Step::Hold([7.0, 8.0], 600),
            ]
        );
    }

    #[test]
    fn nothing_after_a_link_is_an_option() {
        let a = parse(&["--url", "app://x", "--screenshot", "out.png"]).unwrap();
        assert_eq!(a.url.as_deref(), Some("app://x"));
        assert_eq!(a.screenshot, None);
        assert_eq!(parse(&["--url"]).unwrap(), Args::default());
    }

    #[test]
    fn options_may_precede_the_path() {
        let a = parse(&["--scale", "1", "app.hbc"]).unwrap();
        assert_eq!(a.input_path.as_deref(), Some("app.hbc"));
        assert_eq!(a.scale, 1.0);
    }

    #[test]
    fn unknown_options_are_skipped_and_a_second_path_is_an_error() {
        let a = parse(&["--embedder-flag", "a.hbc"]).unwrap();
        assert_eq!(a.input_path.as_deref(), Some("a.hbc"));
        assert!(parse(&["a.hbc", "b.hbc"]).unwrap_err().contains("b.hbc"));
    }

    #[test]
    fn help_flags() {
        assert!(parse(&["-h"]).unwrap().help);
        assert!(parse(&["--help"]).unwrap().help);
        assert!(!parse(&[]).unwrap().help);
    }

    #[test]
    fn rejects_bad_sizes() {
        for bad in [
            "1024", "axb", "0x720", "1024x0", "-1x5", "1024x", "x720", "1.5x2",
        ] {
            let e = parse(&["--size", bad]).unwrap_err();
            assert!(e.contains("--size"), "{bad}: {e}");
        }
    }

    #[test]
    fn rejects_bad_scales() {
        for bad in ["0", "-2", "abc", "nan", "inf", ""] {
            let e = parse(&["--scale", bad]).unwrap_err();
            assert!(e.contains("--scale"), "{bad}: {e}");
        }
    }

    #[test]
    fn rejects_bad_steps() {
        for (flag, bad) in [
            ("--click", "10"),
            ("--click", "a,b"),
            ("--click", "1,"),
            ("--click", ",2"),
            ("--click", "nan,1"),
            ("--click", "1,2,3"),
            ("--drag", "1,2"),
            ("--hover", "1"),
            ("--hold", "1,2"),
            ("--drag", "1,2,3,inf"),
            ("--key", "Entr"),
            ("--wait", "-1"),
            ("--wait", "1.5"),
        ] {
            let e = parse(&[flag, bad]).unwrap_err();
            assert!(e.contains(flag), "{flag} {bad}: {e}");
        }
    }

    #[test]
    fn options_without_a_value_are_errors() {
        for flag in [
            "--screenshot",
            "--size",
            "--scale",
            "--click",
            "--drag",
            "--key",
            "--wait",
        ] {
            let e = parse(&[flag]).unwrap_err();
            assert_eq!(e, format!("{flag} needs a value"));
        }
    }
}
