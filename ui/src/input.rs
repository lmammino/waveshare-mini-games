use embedded_graphics::prelude::Point;

/// Raw touch events as reported by the touch controller (or the mouse in the simulator).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchEvent {
    Down(Point),
    Move(Point),
    Up(Point),
}

/// Higher-level gestures derived from [`TouchEvent`]s by [`GestureDetector`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    /// Finger went down. An app that returns `Handled` captures the rest of the touch.
    Press(Point),
    /// Finger moved more than the tap tolerance while down.
    Drag {
        start: Point,
        at: Point,
    },
    /// Finger lifted without moving far.
    Tap(Point),
    SwipeLeft,
    SwipeRight,
    SwipeUp,
    SwipeDown,
    /// Finger lifted after moving, but not far enough for a swipe.
    Release(Point),
}

impl Gesture {
    pub fn point(&self) -> Option<Point> {
        match *self {
            Gesture::Press(p) | Gesture::Tap(p) | Gesture::Release(p) => Some(p),
            Gesture::Drag { at, .. } => Some(at),
            _ => None,
        }
    }
}

const TAP_SLOP: i32 = 24;
const DRAG_SLOP: i32 = 8;
const SWIPE_MIN: i32 = 70;

#[derive(Default)]
pub struct GestureDetector {
    start: Option<Point>,
}

impl GestureDetector {
    pub const fn new() -> Self {
        Self { start: None }
    }

    pub fn feed(&mut self, ev: TouchEvent) -> Option<Gesture> {
        match ev {
            TouchEvent::Down(p) => {
                self.start = Some(p);
                Some(Gesture::Press(p))
            }
            TouchEvent::Move(p) => {
                let s = self.start?;
                ((p.x - s.x).abs() > DRAG_SLOP || (p.y - s.y).abs() > DRAG_SLOP)
                    .then_some(Gesture::Drag { start: s, at: p })
            }
            TouchEvent::Up(p) => {
                let s = self.start.take()?;
                let (dx, dy) = (p.x - s.x, p.y - s.y);
                Some(if dx.abs() <= TAP_SLOP && dy.abs() <= TAP_SLOP {
                    Gesture::Tap(p)
                } else if dx.abs() >= dy.abs() && dx >= SWIPE_MIN {
                    Gesture::SwipeRight
                } else if dx.abs() >= dy.abs() && dx <= -SWIPE_MIN {
                    Gesture::SwipeLeft
                } else if dy >= SWIPE_MIN {
                    Gesture::SwipeDown
                } else if dy <= -SWIPE_MIN {
                    Gesture::SwipeUp
                } else {
                    Gesture::Release(p)
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tap_and_swipe() {
        let mut g = GestureDetector::new();
        assert_eq!(
            g.feed(TouchEvent::Down(Point::new(10, 10))),
            Some(Gesture::Press(Point::new(10, 10)))
        );
        assert_eq!(
            g.feed(TouchEvent::Up(Point::new(14, 12))),
            Some(Gesture::Tap(Point::new(14, 12)))
        );

        g.feed(TouchEvent::Down(Point::new(10, 100)));
        assert_eq!(g.feed(TouchEvent::Move(Point::new(12, 100))), None);
        assert!(matches!(
            g.feed(TouchEvent::Move(Point::new(60, 100))),
            Some(Gesture::Drag { .. })
        ));
        assert_eq!(
            g.feed(TouchEvent::Up(Point::new(200, 110))),
            Some(Gesture::SwipeRight)
        );

        g.feed(TouchEvent::Down(Point::new(10, 100)));
        assert_eq!(
            g.feed(TouchEvent::Up(Point::new(50, 100))),
            Some(Gesture::Release(Point::new(50, 100)))
        );
    }

    #[test]
    fn up_without_down_is_ignored() {
        let mut g = GestureDetector::new();
        assert_eq!(g.feed(TouchEvent::Up(Point::new(1, 1))), None);
    }
}
