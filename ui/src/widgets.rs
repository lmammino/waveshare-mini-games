use embedded_graphics::{
    mono_font::{MonoFont, MonoTextStyle},
    pixelcolor::Rgb565,
    prelude::*,
    primitives::{PrimitiveStyle, PrimitiveStyleBuilder, Rectangle, RoundedRectangle},
    text::{Alignment, Baseline, Text, TextStyleBuilder},
};

use crate::theme;

/// Draw `s` with its vertical centre at `pos.y`.
pub fn text<D: DrawTarget<Color = Rgb565>>(
    d: &mut D,
    s: &str,
    pos: Point,
    font: &MonoFont<'static>,
    color: Rgb565,
    align: Alignment,
) -> Result<(), D::Error> {
    let cs = MonoTextStyle::new(font, color);
    let ts = TextStyleBuilder::new()
        .alignment(align)
        .baseline(Baseline::Middle)
        .build();
    Text::with_text_style(s, pos, cs, ts).draw(d).map(|_| ())
}

pub fn rounded<D: DrawTarget<Color = Rgb565>>(
    d: &mut D,
    rect: Rectangle,
    radius: u32,
    fill: Option<Rgb565>,
    stroke: Option<(Rgb565, u32)>,
) -> Result<(), D::Error> {
    let mut style = PrimitiveStyleBuilder::new();
    if let Some(c) = fill {
        style = style.fill_color(c);
    }
    if let Some((c, w)) = stroke {
        style = style.stroke_color(c).stroke_width(w);
    }
    RoundedRectangle::with_equal_corners(rect, Size::new(radius, radius))
        .into_styled(style.build())
        .draw(d)
}

/// Segment bitmasks, bit 0 = a (top) … bit 6 = g (middle).
const SEGMENTS: [u8; 10] = [
    0b0111111, 0b0000110, 0b1011011, 0b1001111, 0b1100110, 0b1101101, 0b1111101, 0b0000111,
    0b1111111, 0b1101111,
];

/// Draw one seven-segment digit in a box of `size` with segment thickness `t`.
/// Unlit segments are drawn in `off` so the digit reads like a real LED display.
pub fn seven_seg_digit<D: DrawTarget<Color = Rgb565>>(
    d: &mut D,
    origin: Point,
    size: Size,
    t: u32,
    digit: u8,
    on: Rgb565,
    off: Rgb565,
) -> Result<(), D::Error> {
    let mask = SEGMENTS[(digit % 10) as usize];
    let half = (size.height - 3 * t) / 2;
    let (x, y, w, t, half) = (origin.x, origin.y, size.width as i32, t as i32, half as i32);
    let segs = [
        Rectangle::new(
            Point::new(x + t, y),
            Size::new((w - 2 * t) as u32, t as u32),
        ),
        Rectangle::new(
            Point::new(x + w - t, y + t),
            Size::new(t as u32, half as u32),
        ),
        Rectangle::new(
            Point::new(x + w - t, y + 2 * t + half),
            Size::new(t as u32, half as u32),
        ),
        Rectangle::new(
            Point::new(x + t, y + 2 * t + 2 * half),
            Size::new((w - 2 * t) as u32, t as u32),
        ),
        Rectangle::new(
            Point::new(x, y + 2 * t + half),
            Size::new(t as u32, half as u32),
        ),
        Rectangle::new(Point::new(x, y + t), Size::new(t as u32, half as u32)),
        Rectangle::new(
            Point::new(x + t, y + t + half),
            Size::new((w - 2 * t) as u32, t as u32),
        ),
    ];
    for (i, seg) in segs.iter().enumerate() {
        let lit = mask & (1 << i) != 0;
        seg.into_styled(PrimitiveStyle::with_fill(if lit { on } else { off }))
            .draw(d)?;
    }
    Ok(())
}

pub fn colon<D: DrawTarget<Color = Rgb565>>(
    d: &mut D,
    origin: Point,
    h: u32,
    t: u32,
    color: Rgb565,
) -> Result<(), D::Error> {
    let dot = Size::new(t, t);
    let style = PrimitiveStyle::with_fill(color);
    Rectangle::new(origin + Point::new(0, (h / 3) as i32), dot)
        .into_styled(style)
        .draw(d)?;
    Rectangle::new(origin + Point::new(0, (2 * h / 3) as i32), dot)
        .into_styled(style)
        .draw(d)
}

/// Small horizontal battery glyph, `w`×`h`, filled according to `percent`.
pub fn battery_icon<D: DrawTarget<Color = Rgb565>>(
    d: &mut D,
    origin: Point,
    w: u32,
    h: u32,
    percent: u8,
    charging: bool,
) -> Result<(), D::Error> {
    let body = Rectangle::new(origin, Size::new(w - 3, h));
    body.into_styled(PrimitiveStyle::with_stroke(theme::TEXT, 1))
        .draw(d)?;
    Rectangle::new(
        origin + Point::new((w - 3) as i32, (h / 4) as i32),
        Size::new(3, h / 2),
    )
    .into_styled(PrimitiveStyle::with_fill(theme::TEXT))
    .draw(d)?;
    let inner_w = (w - 7) * percent.min(100) as u32 / 100;
    let color = if charging {
        theme::GREEN
    } else if percent <= 20 {
        theme::RED
    } else {
        theme::TEXT
    };
    Rectangle::new(origin + Point::new(2, 2), Size::new(inner_w, h - 4))
        .into_styled(PrimitiveStyle::with_fill(color))
        .draw(d)
}
