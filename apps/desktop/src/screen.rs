//! Where the window opens. Plain arithmetic, so it can be tested with made up screens.

use serde::{Deserialize, Serialize};

/// In the units of a page, which are larger on a screen with a higher scaling.
pub const SMALLEST: (f64, f64) = (480.0, 400.0);
const FIRST: (f64, f64) = (1360.0, 860.0);
/// The title bar, and how much of it has to be on a screen so that you can take hold of it.
const BAR: f64 = 40.0;
const GRIP: f64 = 160.0;

/// Real pixels, counted over all screens together. Left of the main screen they are negative.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Copy)]
pub struct Screen {
    /// Without the taskbar.
    pub free: Area,
    /// 1.5 at 150%.
    pub scale: f64,
}

/// What is remembered. The place is in real pixels. The size isn't, so that it's the same to the eye on any screen.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    pub x: i32,
    pub y: i32,
    pub width: f64,
    pub height: f64,
    pub maximised: bool,
}

/// The remembered place if you can still reach the title bar there, else the middle of the main screen. Never larger
/// than the free area of the screen it's on.
pub fn open(kept: Option<&Kept>, main: Screen, all: &[Screen]) -> Area {
    if let Some(kept) = kept
        && let Some(screen) = all
            .iter()
            .filter(|s| grip(kept, s) >= 1.0)
            .max_by(|a, b| grip(kept, a).total_cmp(&grip(kept, b)))
    {
        let (width, height) = size((kept.width, kept.height), screen);
        return Area {
            x: kept.x,
            y: kept.y,
            width,
            height,
        };
    }
    let (width, height) = size(kept.map_or(FIRST, |k| (k.width, k.height)), &main);
    let Area { x, y, .. } = main.free;
    Area {
        x: x + (main.free.width - width) / 2,
        y: y + (main.free.height - height) / 2,
        width,
        height,
    }
}

fn size((width, height): (f64, f64), screen: &Screen) -> (i32, i32) {
    let real = |wanted: f64, least: f64, most: i32| {
        ((wanted.max(least) * screen.scale).round() as i32).min(most)
    };
    (
        real(width, SMALLEST.0, screen.free.width),
        real(height, SMALLEST.1, screen.free.height),
    )
}

/// How much of the title bar is on this screen. 1 is enough.
fn grip(kept: &Kept, screen: &Screen) -> f64 {
    let (
        Area {
            x,
            y,
            width,
            height,
        },
        scale,
    ) = (screen.free, screen.scale);
    let bar = (BAR * scale) as i32;
    // A window at the edge has a border you don't see, a few pixels outside the screen.
    if kept.y < y - bar / 4 || kept.y + bar > y + height {
        return 0.0;
    }
    let right = kept.x + (kept.width * scale) as i32;
    f64::from(right.min(x + width) - kept.x.max(x)) / (GRIP * scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn screen(x: i32, y: i32, width: i32, height: i32, scale: f64) -> Screen {
        Screen {
            free: Area {
                x,
                y,
                width,
                height,
            },
            scale,
        }
    }
    /// 1920 x 1080 with a taskbar of 48.
    const MAIN: Screen = screen(0, 0, 1920, 1032, 1.0);
    /// 4K at 150%, right of it.
    const RIGHT: Screen = screen(1920, 0, 3840, 2088, 1.5);
    const LEFT: Screen = screen(-1920, 100, 1920, 1032, 1.0);

    fn kept(x: i32, y: i32, width: f64, height: f64) -> Kept {
        Kept {
            x,
            y,
            width,
            height,
            maximised: false,
        }
    }

    fn inside(a: Area, s: Screen) -> bool {
        let f = s.free;
        a.x >= f.x
            && a.y >= f.y
            && a.x + a.width <= f.x + f.width
            && a.y + a.height <= f.y + f.height
    }

    #[test]
    fn the_first_time_it_opens_in_the_middle_of_the_main_screen() {
        assert_eq!(
            open(None, MAIN, &[LEFT, MAIN, RIGHT]),
            Area {
                x: 280,
                y: 86,
                width: 1360,
                height: 860
            }
        );
        // The same size to the eye, so more pixels.
        assert_eq!(
            open(None, RIGHT, &[MAIN, RIGHT]),
            Area {
                x: 2820,
                y: 399,
                width: 2040,
                height: 1290
            }
        );
    }

    #[test]
    fn it_is_never_larger_than_the_free_area() {
        for small in [
            screen(0, 0, 1366, 720, 1.0),
            screen(0, 48, 1920, 1032, 1.5),
            screen(62, 0, 1858, 1080, 2.0),
        ] {
            let a = open(None, small, &[small]);
            assert!(inside(a, small), "{a:?}");
            let huge = open(Some(&kept(0, 60, 5000.0, 5000.0)), small, &[small]);
            assert!(
                huge.width <= small.free.width && huge.height <= small.free.height,
                "{huge:?}"
            );
        }
    }

    #[test]
    fn it_comes_back_where_it_was() {
        let at = |x, y| open(Some(&kept(x, y, 1000.0, 700.0)), MAIN, &[LEFT, MAIN, RIGHT]);
        assert_eq!(
            at(100, 50),
            Area {
                x: 100,
                y: 50,
                width: 1000,
                height: 700
            }
        );
        assert_eq!(
            at(-1800, 150),
            Area {
                x: -1800,
                y: 150,
                width: 1000,
                height: 700
            }
        );
        assert_eq!(
            at(2500, 300),
            Area {
                x: 2500,
                y: 300,
                width: 1500,
                height: 1050
            }
        );
        // Half over the edge, and against the top with the border you don't see.
        assert_eq!((at(5200, 300).x, at(-7, -1).y), (5200, -1));
        // On two screens at once it counts for the one with most of the title bar.
        assert_eq!(at(1700, 20).width, 1500);
    }

    #[test]
    fn a_screen_that_is_gone_means_the_middle_of_the_main_one() {
        let gone = kept(2500, 300, 1000.0, 700.0);
        let middle = Area {
            x: 460,
            y: 166,
            width: 1000,
            height: 700,
        };
        assert_eq!(open(Some(&gone), MAIN, &[MAIN]), middle);
        assert_eq!(
            open(Some(&kept(-1800, 150, 1000.0, 700.0)), MAIN, &[MAIN, RIGHT]),
            middle
        );
    }

    #[test]
    fn a_title_bar_out_of_reach_means_the_middle_too() {
        for (x, y) in [
            (100, -300),
            (100, 1010),
            (100, 1500),
            (1900, 100),
            (-950, 100),
            (-32000, -32000),
        ] {
            let a = open(Some(&kept(x, y, 1000.0, 700.0)), MAIN, &[MAIN]);
            assert!(inside(a, MAIN), "{x},{y} gave {a:?}");
        }
    }

    #[test]
    fn a_smaller_resolution_makes_it_fit_and_nonsense_gets_the_smallest_size() {
        let small = screen(0, 0, 1280, 672, 1.0);
        assert_eq!(
            open(Some(&kept(0, 0, 1800.0, 1000.0)), small, &[small]),
            small.free
        );
        let a = open(Some(&kept(10, 10, -5.0, f64::NAN)), MAIN, &[MAIN]);
        assert_eq!((a.width, a.height), (480, 400));
    }
}
