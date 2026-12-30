//! Draws the pictures in `assets/pictures`. Run it in `music/` after changing
//! this file or `src/layout.rs`:
//!
//! ```bash
//! cargo run --release --example draw-pictures
//! ```

use std::{f32::consts::TAU, fs::File, io::BufWriter};

use music::layout::*;

type Rgb = [f32; 3];

const fn c(hex: u32) -> Rgb {
    [
        (hex >> 16 & 255) as f32 / 255.0,
        (hex >> 8 & 255) as f32 / 255.0,
        (hex & 255) as f32 / 255.0,
    ]
}

/// C D E F G A and the high C, coloured alike on every instrument.
const NOTE_COLORS: [Rgb; 7] = [
    c(0xE5322D),
    c(0xF5821F),
    c(0xFFD21F),
    c(0x7BC143),
    c(0x1FA88C),
    c(0x7A52C7),
    c(0xE5322D),
];

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}
fn lit(a: Rgb, k: f32) -> Rgb {
    a.map(|v| (v * k).clamp(0.0, 1.0))
}
fn step(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// How much of a pixel is inside, from the distance to the edge (negative inside).
fn inside(d: f32) -> f32 {
    (0.5 - d).clamp(0.0, 1.0)
}
/// Soft shadow around an edge.
fn soft(d: f32, blur: f32) -> f32 {
    1.0 - step(-blur, blur, d)
}
/// Distance to a rectangle with round corners.
fn rounded(x: f32, y: f32, left: f32, top: f32, right: f32, bottom: f32, r: f32) -> f32 {
    let qx = (x - (left + right) / 2.0).abs() - (right - left) / 2.0 + r;
    let qy = (y - (top + bottom) / 2.0).abs() - (bottom - top) / 2.0 + r;
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

fn hash(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
    h = (h ^ h >> 15).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ h >> 12).wrapping_mul(0x297A_2D39);
    ((h ^ h >> 15) & 0xFFFF) as f32 / 65_535.0
}
fn noise(x: f32, y: f32) -> f32 {
    let (i, j) = (x.floor(), y.floor());
    let (u, v) = (step(0.0, 1.0, x - i), step(0.0, 1.0, y - j));
    let (i, j) = (i as i32, j as i32);
    let top = hash(i, j) + (hash(i + 1, j) - hash(i, j)) * u;
    let bottom = hash(i, j + 1) + (hash(i + 1, j + 1) - hash(i, j + 1)) * u;
    top + (bottom - top) * v
}
fn cloud(x: f32, y: f32) -> f32 {
    0.55 * noise(x, y) + 0.3 * noise(x * 2.1 + 7.0, y * 2.1) + 0.15 * noise(x * 4.3, y * 4.3 + 3.0)
}

/// Wood with its grain along x.
fn wood(x: f32, y: f32, light: Rgb, dark: Rgb, lines: f32) -> Rgb {
    let bend = 9.0 * cloud(x / 160.0, y / 70.0);
    let ring = 0.5 + 0.5 * ((y + bend) / lines * TAU).sin();
    let fiber = noise(x / 26.0, y * 1.6);
    mix(
        light,
        dark,
        0.45 * ring.powi(3) + 0.32 * fiber + 0.25 * cloud(x / 90.0, y / 26.0) - 0.12,
    )
}

/// A shiny screw or stud: distance from its middle and its radius.
fn dome(base: Rgb, dx: f32, dy: f32, r: f32, metal: Rgb) -> Rgb {
    let d = dx.hypot(dy) - r;
    let base = mix(
        base,
        c(0x000000),
        0.45 * soft((dx - 1.5).hypot(dy - 2.5) - r, 3.0),
    );
    let light = 0.62 + 0.5 * (-(dx + dy) / (r * 1.6)).clamp(-0.8, 0.9);
    mix(base, lit(metal, light), inside(d))
}

fn piano(x: f32, y: f32, down: bool) -> Rgb {
    let sticker = [0, 1, 2, 3, 4].map(|i: usize| NOTE_COLORS[i]);
    let gap = c(0x1A1512);
    let front = if down { 366.5 } else { 353.0 };
    let key = ((x / WHITE_WIDTH) as usize).min(WHITE_KEYS - 1);
    let (left, right) = (
        key as f32 * WHITE_WIDTH + 1.1,
        (key + 1) as f32 * WHITE_WIDTH - 1.1,
    );

    // The front of an idle key shows below its top.
    let mut col = gap;
    if !down {
        let lip = rounded(x, y, left, 200.0, right, 380.0, 5.0);
        col = mix(col, lit(c(0xCFC6B4), 1.0 - (y - front) / 60.0), inside(lip));
    }
    let top = rounded(x, y, left, -20.0, right, front, 6.0);
    let mut ivory = mix(c(0xF4EFE4), c(0xFFFDF7), step(90.0, 330.0, y));
    // Edges catch the light on the left and lose it on the right.
    ivory = mix(ivory, c(0xFFFFFF), 0.8 * (1.0 - step(0.0, 3.0, x - left)));
    ivory = mix(ivory, c(0xB9AE9C), 0.55 * (1.0 - step(0.0, 5.0, right - x)));
    ivory = mix(ivory, c(0xBDB3A2), 0.8 * (1.0 - step(0.0, 5.0, front - y)));
    if down {
        // Lower than its neighbours, which throw shadows on it.
        ivory = lit(ivory, 0.9);
        ivory = mix(ivory, c(0x3B332B), 0.55 * (1.0 - step(0.0, 13.0, x - left)));
        ivory = mix(ivory, c(0x3B332B), 0.35 * (1.0 - step(0.0, 7.0, right - x)));
    }
    let (sx, sy) = ((left + right) / 2.0, if down { 303.0 } else { 296.0 });
    let spot = (x - sx).hypot(y - sy) - 17.0;
    let paint = lit(
        sticker[key],
        1.08 - 0.012 * (y - sy + 8.0) - if down { 0.1 } else { 0.0 },
    );
    ivory = mix(
        ivory,
        c(0x8C8375),
        0.35 * soft((x - sx).hypot(y - sy - 1.5) - 17.0, 2.0),
    );
    ivory = mix(ivory, paint, inside(spot));
    col = mix(col, ivory, inside(top));

    // Shadow of the lid.
    col = lit(col, 1.0 - 0.6 * (1.0 - step(KEYS_TOP, KEYS_TOP + 26.0, y)));

    for left in BLACK_LEFT {
        let right = left + BLACK_WIDTH;
        let (height, end) = (if down { 4.0 } else { 13.0 }, BLACK_END);
        let shadow = rounded(x - height, y - height * 0.6, left, 0.0, right, end, 5.0);
        col = mix(col, c(0x17120E), 0.6 * soft(shadow, 5.0));
        let body = rounded(x, y, left, 0.0, right, end, 4.0);
        let mut ebony = lit(c(0x1B1A1E), 1.0 + 0.5 * step(end - 20.0, end, y));
        // The raised top: narrower, with a slope to the front.
        let slope = if down { 13.0 } else { 20.0 };
        let face = rounded(x, y, left + 6.0, -20.0, right - 6.0, end - slope, 5.0);
        let sheen = 0.32 * (1.0 - step(0.0, 16.0, x - left - 6.0)) + 0.14 * step(80.0, end, y);
        let top = mix(c(0x2B2A30), c(0x8D8C99), sheen);
        ebony = mix(ebony, if down { lit(top, 0.75) } else { top }, inside(face));
        // A glint on the front edge.
        let glint = (1.0 - ((y - end + slope).abs() / 2.2).min(1.0)) * inside(face - 2.0);
        ebony = mix(ebony, c(0xD8D7E2), glint * if down { 0.35 } else { 0.7 });
        col = mix(
            col,
            lit(
                ebony,
                1.0 - 0.45 * (1.0 - step(KEYS_TOP, KEYS_TOP + 24.0, y)),
            ),
            inside(body),
        );
    }

    // Felt and the glossy lid.
    let felt = lit(
        c(0xA3182A),
        0.8 + 0.4 * hash((x * 1.5) as i32, (y * 1.5) as i32),
    );
    col = mix(col, felt, inside(y - KEYS_TOP));
    let gloss = 0.55 * (-((y - 13.0) / 7.0).powi(2)).exp() + 0.08 * cloud(x / 60.0, y / 12.0);
    let lid = mix(c(0x0D0C10), c(0x8A8892), gloss);
    let lid = mix(lid, c(0xC9A24B), inside((y - 34.0).abs() - 1.2));
    mix(col, lid, inside(y - KEYS_TOP + 7.0))
}

fn bar_edge(x: f32, y: f32, bar: usize) -> f32 {
    let middle = BAR_PITCH * (bar as f32 + 0.5);
    let half = BAR_LENGTH[bar] / 2.0;
    rounded(
        x,
        y,
        middle - BAR_WIDTH / 2.0,
        BAR_MIDDLE - half,
        middle + BAR_WIDTH / 2.0,
        BAR_MIDDLE + half,
        9.0,
    )
}

/// The two rails under the bars come closer together towards the short ones.
fn rails(x: f32) -> [f32; 2] {
    let half = 94.0 - 30.0 * x / LONG as f32;
    [BAR_MIDDLE - half, BAR_MIDDLE + half]
}

fn xylophone(x: f32, y: f32, bars: bool) -> Rgb {
    let mut col = wood(x, y * 0.8, c(0xE9CFA4), c(0xC49A64), 34.0);
    col = lit(
        col,
        1.04 - 0.3 * ((x - 224.0) / 330.0).powi(2) - 0.3 * ((y - 184.0) / 300.0).powi(2),
    );
    for rail in rails(x) {
        col = mix(
            col,
            c(0x3A2412),
            0.5 * soft((y - rail - 7.0).abs() - 10.0, 8.0),
        );
        let round = (y - rail) / 11.0;
        let timber = wood(x, y + rail, c(0xA8703C), c(0x7A4820), 9.0);
        col = mix(
            col,
            lit(timber, 1.15 - 0.6 * (round + 0.35).powi(2)),
            inside((y - rail).abs() - 11.0),
        );
    }
    let bar = ((x / BAR_PITCH) as usize).min(BARS - 1);
    // What the bar hides from the light stays dark even while it jumps.
    let shadow = bar_edge(x - 4.0, y - 8.0, bar);
    col = mix(col, c(0x2A1808), 0.55 * soft(shadow, 7.0));
    if !bars {
        return col;
    }
    let edge = bar_edge(x, y, bar);
    let middle = BAR_PITCH * (bar as f32 + 0.5);
    let across = (x - middle) / (BAR_WIDTH / 2.0);
    let color = NOTE_COLORS[[0, 1, 2, 4, 5, 6][bar]];
    // Painted wood under varnish: rounded, with a long window-like reflection.
    let mut paint = lit(
        color,
        1.06 - 0.38 * (across + 0.15).powi(2) + 0.06 * noise(x / 2.0, y / 40.0),
    );
    let streak = (-((across + 0.48) / 0.13).powi(2)).exp()
        + 0.35 * (-((across + 0.16) / 0.06).powi(2)).exp();
    paint = mix(paint, c(0xFFFFFF), 0.55 * streak * step(0.0, 16.0, -edge));
    paint = mix(paint, lit(color, 0.55), 0.8 * (1.0 - step(0.0, 5.0, -edge)));
    // The arch cut out below makes the middle look a little darker.
    paint = lit(
        paint,
        1.0 - 0.1 * (-((y - BAR_MIDDLE) / 42.0).powi(2)).exp(),
    );
    for rail in rails(middle) {
        paint = dome(paint, x - middle, y - rail, 7.0, c(0xF1F1F5));
        let slot = (x - middle - (y - rail) * 0.4).abs() - 0.9;
        paint = mix(
            paint,
            c(0x55555E),
            0.8 * inside(slot) * inside((x - middle).hypot(y - rail) - 5.0),
        );
    }
    mix(col, paint, inside(edge))
}

fn fretboard(
    col: Rgb,
    x: f32,
    y: f32,
    edges: [f32; 2],
    end: f32,
    frets: &[f32],
    dots: &[(f32, f32)],
) -> Rgb {
    let board = rounded(x, y, -30.0, edges[0], end, edges[1], 3.0);
    let col = mix(
        col,
        c(0x120A05),
        0.6 * soft(
            rounded(x - 4.0, y - 5.0, -30.0, edges[0], end, edges[1], 4.0),
            7.0,
        ),
    );
    let mut rosewood = wood(x, y, c(0x553322), c(0x2C1810), 13.0);
    rosewood = lit(rosewood, 1.1 - 0.2 * step(end - 8.0, end, x));
    for (fx, fy) in dots {
        let pearl = mix(c(0xF6F2E8), c(0xBFD3D6), cloud(x / 5.0, y / 5.0));
        rosewood = mix(rosewood, pearl, inside((x - fx).hypot(y - fy) - 8.0));
    }
    for f in frets {
        rosewood = mix(
            rosewood,
            c(0x0A0503),
            0.6 * soft((x - f - 3.5).abs() - 1.5, 2.5),
        );
        rosewood = mix(
            rosewood,
            lit(c(0xDDDAD0), 1.15 - 0.22 * (x - f).abs()),
            inside((x - f).abs() - 2.1),
        );
    }
    mix(col, rosewood, inside(board))
}

fn guitar(x: f32, y: f32) -> Rgb {
    let spruce = wood(x, y, c(0xF3C277), c(0xD0893B), 7.5);
    let mut col = lit(
        spruce,
        1.05 - 0.22 * ((x - 250.0) / 300.0).powi(2) - 0.25 * ((y - 184.0) / 260.0).powi(2),
    );
    let (hx, hy) = (x - 232.0, y - 184.0);
    let r = hx.hypot(hy);
    // Rosette: rings of dark and light wood around a mosaic.
    let ring = |r0: f32, w: f32| inside((r - r0).abs() - w);
    col = mix(col, c(0x3B2112), ring(135.0, 14.0));
    let tile = ((hy.atan2(hx) / TAU * 84.0).floor() as i32 + ((r - 125.0) / 6.7).floor() as i32)
        .rem_euclid(3);
    col = mix(
        col,
        [c(0xE9C68B), c(0x8E3B21), c(0x2D5A50)][tile as usize],
        ring(135.0, 10.0),
    );
    col = mix(col, c(0xF0DDB0), ring(150.5, 0.9) + ring(119.5, 0.9));
    // The hole, with the back of the guitar faintly visible.
    let inner = mix(
        c(0x1C0F07),
        c(0x5B361B),
        0.55 * step(-30.0, 118.0, hx * 0.5 + hy),
    );
    let inner = lit(
        inner,
        0.45 + 0.55 * step(116.0, 60.0, r) + 0.15 * cloud(x / 30.0, y / 8.0),
    );
    col = mix(col, inner, inside(r - 112.0));
    col = mix(
        col,
        c(0xFFE2AE),
        0.7 * ring(113.0, 1.1) * step(-60.0, 90.0, hx + hy),
    );

    col = fretboard(
        col,
        x,
        y,
        [22.0, 346.0],
        96.0,
        &[14.0, 58.0],
        &[(36.0, 184.0)],
    );

    // Bridge, saddle and pins.
    let bridge = rounded(x, y, 404.0, 8.0, 470.0, 360.0, 10.0);
    col = mix(
        col,
        c(0x2A1405),
        0.6 * soft(
            rounded(x + 3.0, y - 6.0, 404.0, 8.0, 470.0, 360.0, 10.0),
            8.0,
        ),
    );
    col = mix(
        col,
        lit(wood(x, y, c(0x5A3421), c(0x331B10), 11.0), 1.1),
        inside(bridge),
    );
    col = mix(
        col,
        lit(c(0xF7F1E2), 1.05 - 0.05 * (x - 424.0).abs()),
        inside(rounded(x, y, 420.5, 24.0, 427.5, 344.0, 3.0)),
    );
    for s in GUITAR_STRINGS {
        col = dome(col, x - 441.0, y - s, 6.5, c(0xF4EFE2));
    }
    col
}

fn bass(x: f32, y: f32) -> Rgb {
    // Sunburst under a thick varnish.
    let r = ((x - 235.0) / 300.0).hypot((y - 184.0) / 235.0);
    let grain = wood(x, y, c(0xF2A93B), c(0xC97A1E), 22.0);
    let mut col = mix(
        grain,
        wood(x, y, c(0xB5301C), c(0x7E1710), 22.0),
        step(0.25, 0.72, r),
    );
    col = mix(col, c(0x1D0A08), step(0.66, 1.05, r));
    col = mix(
        col,
        c(0xFFFFFF),
        0.16 * (-((y - 0.25 * x + 40.0) / 26.0).powi(2)).exp(),
    );

    col = fretboard(col, x, y, [16.0, 352.0], 74.0, &[36.0], &[]);

    // Pickups, with a pair of magnets under each string.
    for px in [170.0, 306.0] {
        let shape =
            |dx: f32, dy: f32| rounded(x - dx, y - dy, px - 25.0, 22.0, px + 25.0, 346.0, 9.0);
        col = mix(col, c(0x140605), 0.6 * soft(shape(4.0, 6.0), 7.0));
        let plastic = mix(
            c(0x1B1B1F),
            c(0x6D6D78),
            0.7 * (-((x - px + 17.0) / 4.0).powi(2)).exp(),
        );
        col = mix(col, plastic, inside(shape(0.0, 0.0)));
        for s in BASS_STRINGS {
            for side in [-15.0, 15.0] {
                col = dome(col, x - px, y - s - side, 6.0, c(0xCBCBD3));
            }
        }
    }

    // Chrome bridge with a saddle for each string.
    let plate = |dx: f32, dy: f32| rounded(x - dx, y - dy, 396.0, 14.0, 470.0, 354.0, 6.0);
    col = mix(col, c(0x140605), 0.6 * soft(plate(-3.0, 6.0), 7.0));
    let chrome = mix(
        c(0x8E9099),
        c(0xF4F5F8),
        0.5 + 0.5 * (y / 46.0 + x / 60.0).sin(),
    );
    col = mix(col, chrome, inside(plate(0.0, 0.0)));
    for s in BASS_STRINGS {
        let saddle = rounded(x, y, 410.0, s - 23.0, 436.0, s + 23.0, 5.0);
        col = mix(
            col,
            c(0x23242A),
            0.6 * soft(
                rounded(x, y - 3.0, 410.0, s - 23.0, 436.0, s + 23.0, 5.0),
                4.0,
            ),
        );
        let round = (x - 423.0) / 13.0;
        col = mix(
            col,
            lit(c(0xE9EAEE), 1.1 - 0.5 * (round + 0.35).powi(2)),
            inside(saddle),
        );
        for thread in [-15.0, 15.0] {
            col = dome(col, x - 423.0, y - s - thread, 3.6, c(0x9A9CA6));
        }
    }
    col
}

/// A striped blanket to lay the maracas on.
fn blanket(x: f32, y: f32) -> Rgb {
    const STRIPES: [(f32, Rgb); 12] = [
        (34.0, c(0xE8542F)),
        (10.0, c(0xFFD257)),
        (26.0, c(0x1E8C8A)),
        (6.0, c(0xFFF3D6)),
        (30.0, c(0xF2963A)),
        (10.0, c(0x8C2F5B)),
        (28.0, c(0xFFD257)),
        (8.0, c(0x1E8C8A)),
        (34.0, c(0xD63B4A)),
        (8.0, c(0xFFF3D6)),
        (26.0, c(0x2F6FA8)),
        (12.0, c(0xFFD257)),
    ];
    let total: f32 = STRIPES.iter().map(|s| s.0).sum();
    let mut at = (x + 26.0 + 0.8 * noise(x / 3.0, y / 3.0)).rem_euclid(total);
    let mut col = STRIPES[0].1;
    for (width, color) in STRIPES {
        if at < width {
            col = color;
            break;
        }
        at -= width;
    }
    // Woven threads and soft folds.
    let weave = 0.5 + 0.5 * (x * 2.1).sin() * (y * 2.1).sin();
    let col = lit(col, 0.84 + 0.14 * weave + 0.12 * cloud(x / 90.0, y / 60.0));
    lit(
        mix(col, c(0xFFE9C4), 0.12),
        1.0 - 0.45 * ((x - 224.0) / 300.0).hypot((y - 170.0) / 270.0).powi(3),
    )
}

fn maraca(x: f32, y: f32, paint: Rgb, band: Rgb) -> [f32; 4] {
    let m = MARACA_WIDTH as f32 / 2.0;
    // Handle: a turned stick with a knob at the end.
    let along = (y - 170.0) / 160.0;
    let half = 11.0 + 3.5 * along + 4.0 * (-((y - 322.0) / 12.0).powi(2)).exp();
    let handle = ((x - m).abs() - half).max(165.0 - y).max(if y > 318.0 {
        ((x - m) / half * 1.0).hypot((y - 318.0) / 18.0) * half - half
    } else {
        -99.0
    });
    let round = (x - m) / half;
    let mut stick = lit(
        wood(y, x * 1.4, c(0xE2B271), c(0xAE7434), 9.0),
        1.12 - 0.62 * (round + 0.35).powi(2),
    );
    // The gourd throws a shadow on it; coloured thread is wound around the neck.
    if (196.0..216.0).contains(&y) {
        stick = lit(
            mix(band, paint, inside(((y - 206.0).abs() - 4.0) * 2.0)),
            (1.1 - 0.6 * (round + 0.3).powi(2)) * (0.86 + 0.14 * (y * 2.6).sin()),
        );
    }
    stick = lit(stick, 0.45 + 0.55 * step(184.0, 212.0, y));

    // Gourd.
    let (rx, ry) = (76.0, 92.0);
    let (nx, ny) = ((x - m) / rx, (y - 98.0) / ry);
    let q = nx.hypot(ny);
    let gourd = (q - 1.0) * rx;
    let nz = (1.0 - q * q).max(0.0).sqrt();
    // Bands bend around the ball.
    let lat = (y - 98.0) + 13.0 * nz - 6.5;
    let lon = nx.atan2(nz.max(0.02)) * 5.0;
    let zig = 7.0 * (1.0 - 2.0 * ((lon * 0.8).rem_euclid(1.0) - 0.5).abs() * 2.0 + 0.0);
    let cream = c(0xFFF1D0);
    let mut skin = paint;
    skin = mix(skin, band, inside((lat - 6.0).abs() - 25.0));
    skin = mix(skin, cream, inside((lat - 6.0 + zig).abs() - 6.0));
    skin = mix(
        skin,
        cream,
        inside((lat + 24.0).abs() - 2.6) + inside((lat - 36.0).abs() - 2.6),
    );
    let dot = ((lon * 1.1).rem_euclid(1.0) - 0.5) * 13.0;
    skin = mix(
        skin,
        cream,
        inside(dot.hypot(lat + 44.0) - 4.2) + inside(dot.hypot(lat - 55.0) - 4.2),
    );
    let light = (-0.45 * nx - 0.55 * ny + 0.70 * nz).max(0.0);
    let mut ball = lit(skin, 0.36 + 0.82 * light);
    ball = mix(
        ball,
        c(0xFFFFFF),
        0.85 * step(0.965, 0.995, (-0.33 * nx - 0.42 * ny + 0.845 * nz).max(0.0)),
    );
    ball = mix(ball, lit(paint, 0.4), 0.4 * step(0.86, 1.0, q));

    let (on_ball, on_stick) = (inside(gourd), inside(handle));
    let col = mix(stick, ball, on_ball);
    [col[0], col[1], col[2], on_ball.max(on_stick)]
}

/// Metal seen from above that was turned on a lathe: bright beams from the middle.
fn beams(dx: f32, dy: f32, turns: f32) -> f32 {
    let a = dy.atan2(dx);
    0.5 + 0.5 * (a * turns + 0.6).cos() * (0.75 + 0.25 * (a * 5.0 + 1.0).cos())
}

/// A drum seen from above: skin, metal hoop with screws, and a bit of its shell.
#[allow(clippy::too_many_arguments)]
fn skin(
    col: Rgb,
    x: f32,
    y: f32,
    (cx, cy, r): (f32, f32, f32),
    shell: Rgb,
    hide: Rgb,
    screws: u32,
    wear: f32,
) -> Rgb {
    let (dx, dy) = (x - cx, y - cy);
    let d = dx.hypot(dy);
    // Shell, then hoop, then skin.
    let round = |edge: f32, width: f32| ((d - edge) / width).clamp(-1.0, 1.0);
    let slope = -(dx + dy) / (d.max(1.0) * 1.414);
    let mut c0 = lit(shell, 0.75 + 0.45 * slope);
    let hoop = lit(
        mix(c(0x8B8D96), c(0xF7F8FB), beams(dx, dy, 2.0)),
        1.12 - 0.45 * (round(r - 9.0, 6.0) * slope + 0.3).powi(2),
    );
    c0 = mix(c0, hoop, inside((d - r + 9.0).abs() - 5.5));
    for i in 0..screws {
        let a = (i as f32 + 0.5) / screws as f32 * TAU;
        c0 = dome(
            c0,
            dx - (r - 6.5) * a.cos(),
            dy - (r - 6.5) * a.sin(),
            5.5,
            c(0xE4E5EA),
        );
    }
    let inner = r - 14.0;
    let mut top = lit(
        hide,
        0.97 + 0.07 * slope * d / r + 0.06 * (cloud(x / 34.0, y / 34.0) - 0.5),
    );
    // Worn where it is played, and darker under the hoop.
    top = mix(
        top,
        lit(hide, 0.8),
        wear * step(0.62, 0.1, d / r) * cloud(x / 16.0, y / 16.0),
    );
    top = lit(
        top,
        1.0 - 0.4 * step(inner - 9.0, inner + 1.0, d - 3.0 * slope),
    );
    top = mix(
        top,
        c(0xFFFFFF),
        0.28 * step(0.55, 0.0, (dx / r + 0.38).hypot(dy / r + 0.42)),
    );
    c0 = mix(c0, top, inside(d - inner));
    mix(col, c0, inside(d - r))
}

fn below(col: Rgb, x: f32, y: f32, (cx, cy, r): (f32, f32, f32), far: f32) -> Rgb {
    mix(
        col,
        c(0x140A06),
        0.62 * soft((x - cx - far * 0.6).hypot(y - cy - far) - r, far),
    )
}

fn drums(x: f32, y: f32, with: bool) -> Rgb {
    // A round rug on a wooden stage.
    let mut col = wood(x, y, c(0xC58B52), c(0x8B5529), 24.0);
    col = mix(
        col,
        c(0x2A170B),
        0.7 * inside((y.rem_euclid(46.0) - 23.0).abs() - 0.9),
    );
    let r = ((x - 224.0) / 1.22).hypot(y - 190.0);
    let mut rug = c(0x27507E);
    for (from, to, color) in [
        (150.0, 164.0, c(0xE9B94A)),
        (118.0, 126.0, c(0xF3E3BD)),
        (60.0, 84.0, c(0xB63A32)),
        (0.0, 26.0, c(0xE9B94A)),
    ] {
        rug = mix(rug, color, inside(from - r) * inside(r - to));
    }
    rug = lit(rug, 0.8 + 0.25 * hash((x * 1.3) as i32, (y * 1.3) as i32));
    col = mix(col, c(0x1C0F07), 0.5 * soft(r - 180.0, 6.0));
    col = mix(col, rug, inside(r - 176.0));
    // Two sticks.
    for (x0, y0, x1, y1) in [(22.0, 22.0, 196.0, 62.0), (30.0, 74.0, 200.0, 24.0)] {
        let stick = |ox: f32, oy: f32| {
            let (px, py, vx, vy) = (x - ox - x0, y - oy - y0, x1 - x0, y1 - y0);
            let t = ((px * vx + py * vy) / (vx * vx + vy * vy)).clamp(0.0, 1.0);
            let side = (px * vy - py * vx) / f32::hypot(vx, vy);
            let half = 6.0 - 2.6 * step(0.7, 0.93, t) + 2.4 * step(0.945, 0.965, t);
            ((px - vx * t).hypot(py - vy * t) - half, side / half)
        };
        col = mix(col, c(0x140A06), 0.55 * soft(stick(4.0, 6.0).0, 4.0));
        let (d, side) = stick(0.0, 0.0);
        let hickory = wood(x * 0.9, y * 2.0, c(0xF1D3A0), c(0xD2A466), 7.0);
        col = mix(
            col,
            lit(hickory, 1.1 - 0.5 * (side - 0.35).powi(2)),
            inside(d),
        );
    }
    for d in DRUMS {
        col = below(col, x, y, d, 13.0);
    }
    if !with {
        return col;
    }
    let [big, snare, cymbal] = DRUMS;
    col = skin(col, x, y, big, c(0xC4222B), c(0xF6F1E4), 8, 0.35);
    // A star in the middle of the big drum shows where to hit.
    let (dx, dy) = (x - big.0, y - big.1);
    // Angle from the nearest point of the star, then the distance to the edge from there.
    let a = ((dx.atan2(-dy) / TAU * 5.0 + 0.5).rem_euclid(1.0) - 0.5).abs() * TAU / 5.0;
    let (far, tip) = (dx.hypot(dy), (46.0, 0.0));
    let notch = (21.0 * (TAU / 10.0).cos(), 21.0 * (TAU / 10.0).sin());
    let (ex, ey) = (notch.0 - tip.0, notch.1 - tip.1);
    let star = ((far * a.cos() - tip.0) * -ey + far * a.sin() * ex) / -f32::hypot(ex, ey);
    col = mix(
        col,
        lit(c(0xE5322D), 1.05 - 0.002 * (dx + dy)),
        0.92 * inside(star),
    );
    col = skin(col, x, y, snare, c(0x2C6FB8), c(0xFBFAF6), 8, 0.5);
    col = mix(
        col,
        c(0x2C6FB8),
        0.8 * inside(((x - snare.0).hypot(y - snare.1) - 30.0).abs() - 3.0),
    );

    let (cx, cy, r) = cymbal;
    let (dx, dy) = (x - cx, y - cy);
    let d = dx.hypot(dy);
    let mut brass = mix(c(0xA8741A), c(0xFFE9A0), beams(dx, dy, 2.0).powf(1.3));
    brass = lit(
        brass,
        0.96 + 0.07 * (d * 1.9).sin() + 0.05 * (d * 0.62).sin(),
    );
    brass = lit(brass, 1.0 - 0.35 * step(r - 3.5, r, d));
    // The bell in the middle, with its felt and wing nut.
    brass = mix(brass, c(0x5A3A08), 0.45 * inside((d - 22.0).abs() - 1.5));
    let slope = -(dx + dy) / 30.0;
    brass = mix(
        brass,
        lit(c(0xF1C85A), 0.95 + 0.4 * slope),
        inside(d - 21.0),
    );
    brass = mix(brass, c(0x37302C), inside(d - 9.0));
    brass = dome(brass, dx, dy, 5.0, c(0xE4E5EA));
    mix(col, brass, inside(d - r))
}

fn bongos(x: f32, y: f32, with: bool) -> Rgb {
    // Beach: sand and a bit of palm shade.
    let grain = hash((x * 1.7) as i32, (y * 1.7) as i32);
    let ripple = 0.5 + 0.5 * ((y + 14.0 * cloud(x / 70.0, y / 50.0)) / 17.0 * TAU / 2.0).sin();
    let mut col = mix(
        c(0xF2D49B),
        c(0xD9AE6C),
        0.35 * ripple + 0.35 * grain + 0.2 * cloud(x / 60.0, y / 60.0),
    );
    for (i, at) in [(0, 0.2f32), (1, 0.55), (2, 0.9), (3, 1.28)] {
        // Leaves of a palm above, as shadows.
        let (dx, dy) = (x + 10.0, y + 26.0);
        let along = dx * at.cos() + dy * at.sin();
        let across = dy * at.cos() - dx * at.sin() - along * along * 0.0007 * (i as f32 - 1.5);
        let comb = 24.0 * (0.35 + 0.65 * (along / 11.0 + across.abs() / 14.0).sin().abs());
        let leaf = across.abs() - comb * step(0.0, 60.0, along) * step(330.0, 120.0, along);
        col = mix(
            col,
            c(0x7D5B34),
            0.38 * soft(leaf, 5.0) * step(10.0, 50.0, along) * step(330.0, 260.0, along),
        );
    }
    let [low, high] = BONGOS;
    // The block that holds them together.
    let block = |o: f32| rounded(x - o, y - o * 1.4, 215.0, 122.0, 285.0, 246.0, 8.0);
    col = mix(col, c(0x2A170B), 0.55 * soft(block(6.0), 8.0));
    col = mix(
        col,
        lit(
            wood(y, x, c(0xA4582C), c(0x6B3115), 12.0),
            1.1 - 0.004 * (y - 122.0),
        ),
        inside(block(0.0)),
    );
    for d in BONGOS {
        col = below(col, x, y, d, 15.0);
    }
    if !with {
        return col;
    }
    for (d, shell, hide) in [
        (low, c(0xB4532A), c(0xEED9B0)),
        (high, c(0xB4532A), c(0xF5E6C6)),
    ] {
        col = skin(col, x, y, d, shell, hide, 5, 0.9);
        // Coloured rings, like the notes of the other instruments.
        let far = (x - d.0).hypot(y - d.1);
        let ring = if d.2 > 100.0 {
            NOTE_COLORS[0]
        } else {
            NOTE_COLORS[4]
        };
        col = mix(col, ring, 0.75 * inside((far - d.2 * 0.62).abs() - 3.5));
    }
    col
}

fn handpan(x: f32, y: f32, with: bool) -> Rgb {
    let (cx, cy, r) = PAN;
    let (dx, dy) = (x - cx, y - cy);
    let d = dx.hypot(dy);
    // A woven mat with a wreath of petals around the instrument.
    let weave = 0.5 + 0.5 * (x * 1.9).sin() * (y * 1.9).sin();
    let mut col = lit(
        c(0x1F6F78),
        0.82 + 0.16 * weave + 0.14 * cloud(x / 70.0, y / 70.0),
    );
    let a = dy.atan2(dx) / TAU * 28.0;
    let petal = (a.rem_euclid(1.0) - 0.5).abs() * 2.0;
    for (from, to, color) in [(196.0, 232.0, c(0xF2B84B)), (238.0, 280.0, c(0xE8734A))] {
        let t = ((d - from) / (to - from)).clamp(0.0, 1.0);
        let edge = (petal - (1.0 - (2.0 * t - 1.0).powi(2)).max(0.0).sqrt() * 0.86) * 20.0;
        col = mix(
            col,
            lit(color, 0.86 + 0.16 * weave),
            inside(edge) * inside(from - d) * inside(d - to),
        );
    }
    col = below(col, x, y, PAN, 12.0);

    // Steel, tinted by the heat of the oven: golden in the middle, blue outside.
    let t = d / r;
    let mut steel = mix(c(0xC9A368), c(0x8D7F86), step(0.15, 0.62, t));
    steel = mix(steel, c(0x55728F), step(0.55, 1.0, t));
    // A shallow dome, lit from the top left.
    let slope = -(dx + dy) / (d.max(1.0) * 1.414);
    steel = lit(
        steel,
        0.98 + 0.34 * slope * t * t + 0.07 * (cloud(x / 40.0, y / 40.0) - 0.5),
    );
    steel = lit(steel, 0.98 + 0.04 * noise(d * 1.4, dy.atan2(dx) * 3.0));
    steel = mix(
        steel,
        c(0xFFFFFF),
        0.3 * step(0.42, 0.0, (dx / r + 0.42).hypot(dy / r + 0.48)),
    );
    // Polished: streaks of light turn around the middle, broken up by fine brushing.
    let sheen = beams(dx, dy, 2.0).powi(3) * step(0.12, 0.5, t) * step(1.0, 0.8, t);
    let brushed = 0.72 + 0.28 * noise(d * 2.2, dy.atan2(dx) * 9.0);
    steel = mix(steel, c(0xF4F8FF), 0.62 * sheen * brushed);
    steel = lit(
        steel,
        1.0 - 0.22 * (1.0 - beams(dx, dy, 2.0)).powi(3) * step(0.2, 0.6, t),
    );
    // The rim where the two halves are glued together.
    let rim = ((d - r + 4.0) / 4.0).clamp(-1.0, 1.0);
    steel = mix(
        steel,
        lit(c(0x8C6A3E), 1.0 + 0.5 * slope - 0.3 * rim * rim),
        inside(r - 8.0 - d),
    );
    steel = mix(steel, c(0x2A2320), 0.6 * inside((d - r + 8.5).abs() - 0.8));
    col = mix(col, steel, inside(d - r));
    if !with {
        return col;
    }

    // Colours of A, C, D, E, G, A, C, D, E.
    const COLORS: [usize; 9] = [5, 0, 1, 2, 4, 5, 0, 1, 2];
    for (i, (nx, ny, nr)) in PAN_NOTES.into_iter().enumerate() {
        let (dx, dy) = (x - nx, y - ny);
        let d = dx.hypot(dy);
        if d > nr + 1.0 {
            continue;
        }
        let slope = -(dx + dy) / (d.max(1.0) * 1.414);
        let color = NOTE_COLORS[COLORS[i]];
        // Hammered flat, with a soft crease around it...
        let mut note = lit(steel, 1.06 - 0.16 * slope * step(0.45, 1.0, d / nr));
        note = mix(
            note,
            lit(color, 1.0 + 0.25 * slope),
            0.92 * inside((d - nr + 3.5).abs() - 2.6),
        );
        // ...and in the middle a dimple, or the dome of the lowest note.
        let (size, sign) = if i == 0 {
            (nr * 0.62, 1.0)
        } else {
            (nr * 0.42, -1.0)
        };
        let q = (d / size).min(1.0);
        let bump = lit(
            mix(steel, c(0xE9C68A), 0.35),
            1.0 + 0.85 * sign * slope * q * (1.25 - 0.5 * q),
        );
        note = mix(note, bump, inside(d - size));
        if i == 0 {
            let glint = (dx / size + 0.36).hypot(dy / size + 0.4);
            note = mix(note, c(0xFFFFFF), 0.7 * step(0.4, 0.05, glint));
        }
        note = mix(note, c(0x33291F), 0.35 * inside((d - size).abs() - 0.7));
        col = mix(col, note, inside(d - nr));
    }
    col
}

/// Half the width of a bell at `t` between its shoulder (0) and its mouth (1).
fn bell_half(t: f32, wide: f32) -> f32 {
    let shoulder = (1.0 - (1.0 - (t / 0.2).min(1.0)).powi(2)).max(0.0).sqrt();
    wide * (0.56 * shoulder + 0.10 * t + 0.34 * t.powi(5))
}

fn bells(x: f32, y: f32, with: bool) -> Rgb {
    // Evening sky with a few soft stars.
    let mut col = mix(
        c(0x1B2A5E),
        c(0x7A4F9A),
        step(0.0, 368.0, y + 40.0 * cloud(x / 150.0, y / 60.0)),
    );
    col = mix(
        col,
        c(0xF2A7A0),
        0.55 * step(230.0, 380.0, y + 30.0 * cloud(x / 120.0, 9.0)),
    );
    let (gx, gy) = ((x / 56.0).floor(), (y / 52.0).floor());
    let (sx, sy) = (hash(gx as i32, gy as i32), hash(gx as i32 + 91, gy as i32));
    let star = (x - (gx + 0.2 + 0.6 * sx) * 56.0).hypot(y - (gy + 0.2 + 0.6 * sy) * 52.0);
    col = mix(
        col,
        c(0xFFF6D8),
        (0.9 - 0.5 * sx) * (-(star / (1.4 + sy)).powi(2)).exp() * step(330.0, 200.0, y),
    );

    // The beam they hang from.
    let beam = |o: f32| rounded(x, y - o, -20.0, 8.0, 470.0, 34.0, 8.0);
    col = mix(col, c(0x0C0F24), 0.5 * soft(beam(6.0), 7.0));
    let round = (y - 21.0) / 13.0;
    col = mix(
        col,
        lit(
            wood(x, y, c(0xC98A4B), c(0x8A5325), 9.0),
            1.15 - 0.55 * (round + 0.35).powi(2),
        ),
        inside(beam(0.0)),
    );

    let i = ((x / BELL_PITCH) as usize).min(BELLS - 1);
    let dx = x - BELL_PITCH * (i as f32 + 0.5);
    col = dome(col, dx, y - 28.0, 6.0, c(0xE8E8EE));
    if !with {
        return col;
    }
    let color = NOTE_COLORS[[0, 1, 2, 4, 5, 6][i]];
    let end = BELL_END[i];
    let mouth = end - 26.0;
    let height = 122.0 - 5.5 * i as f32;
    let top = mouth - height;
    let wide = 33.5 - 0.9 * i as f32;
    // Ribbon and ring.
    let ribbon = (dx.abs() - 5.5 - 1.2 * ((y - 40.0) / 12.0).sin().abs())
        .max(BELL_TOP - y)
        .max(y - top + 8.0);
    col = mix(
        col,
        lit(
            mix(color, c(0xFFFFFF), 0.25),
            1.05 - 0.05 * (dx + 2.0).abs(),
        ),
        inside(ribbon),
    );
    let ring = (dx.hypot(y - top + 7.0) - 9.0).abs() - 2.6;
    col = mix(
        col,
        lit(c(0xF2D27A), 1.0 - 0.05 * (dx + y - top + 7.0)),
        inside(ring),
    );
    // Clapper, hanging out below.
    let ball = dx.hypot(y - mouth - 12.0) - 10.0;
    col = mix(
        col,
        c(0x3A2A12),
        inside((dx.abs() - 2.0).max(mouth - 6.0 - y).max(y - mouth - 8.0)),
    );
    if ball < 1.0 {
        col = mix(
            col,
            lit(c(0xE0B451), 0.75 - 0.045 * (dx + y - mouth - 12.0)),
            inside(ball),
        );
    }
    // The dark inside, seen a little from below.
    let lip = (dx / wide).hypot((y - mouth) / 6.5);
    col = mix(
        col,
        c(0x2B1708),
        inside((lip - 1.0) * 6.5) * inside(mouth - y - 1.0),
    );
    let t = (y - top) / height;
    if (-0.02..=1.03).contains(&t) {
        let half = bell_half(t.clamp(0.0, 1.0), wide);
        // The rim curves like a smile.
        let curve = mouth + 5.0 * (1.0 - (dx / wide).powi(2)).max(0.0).sqrt() - y;
        let across = (dx / half.max(1.0)).clamp(-1.0, 1.0);
        let shine = |at: f32, w: f32| (-((across - at) / w).powi(2)).exp();
        let mut metal = lit(color, 0.98 - 0.5 * (across + 0.2).powi(2));
        metal = mix(
            metal,
            c(0xFFFFFF),
            0.72 * shine(-0.46, 0.13) + 0.18 * shine(-0.1, 0.2),
        );
        metal = mix(metal, mix(color, c(0xFFFFFF), 0.4), 0.45 * shine(0.86, 0.1));
        // Golden bands.
        for (at, w) in [(0.17, 2.4), (0.80, 1.6), (0.97, 5.0)] {
            let gold = lit(
                c(0xF3C955),
                1.05 - 0.55 * (across + 0.25).powi(2) + 0.5 * shine(-0.46, 0.12),
            );
            metal = mix(metal, gold, inside((y - top - at * height).abs() - w));
        }
        col = mix(
            col,
            metal,
            inside(dx.abs() - half) * inside(top - y).max(0.0) * inside(-curve),
        );
    }
    col
}

/// A shiny round pipe: `side` runs from -1 to 1 across it, light comes from -1.
fn pipe(side: f32) -> Rgb {
    let base = mix(c(0xFFD871), c(0x8A5410), step(-0.5, 1.0, side));
    let base = mix(
        base,
        c(0xFFF8DC),
        0.9 * (-((side + 0.42) / 0.16).powi(2)).exp(),
    );
    let base = mix(
        base,
        c(0x6B3D08),
        0.5 * (-((side - 0.18) / 0.12).powi(2)).exp(),
    );
    mix(base, c(0xE9A93C), 0.55 * step(0.62, 0.95, side))
}

fn trumpet(x: f32, y: f32, down: bool) -> Rgb {
    // A stage curtain in the spotlight.
    let fold = (x / 15.0 + 1.6 * cloud(x / 90.0, y / 240.0)).sin();
    let mut col = lit(c(0x2A3F8F), 0.72 + 0.26 * fold);
    let spot = ((x - 236.0) / 270.0).hypot((y - 120.0) / 190.0);
    col = mix(
        lit(col, 0.45),
        lit(mix(col, c(0xB9C8FF), 0.22), 1.25),
        step(1.1, 0.1, spot),
    );

    let shade = |col: Rgb, d: f32| mix(col, c(0x070B22), 0.5 * soft(d, 7.0));
    // A pipe along the outline of a flat ring: distance to its middle line, positive outside.
    let bend_right = |x: f32, y: f32| {
        // Mouthpiece pipe: along y = 74 to the right, around, and back along y = 170.
        if x < 322.0 {
            if y < 122.0 { 74.0 - y } else { y - 170.0 }
        } else {
            (x - 322.0).hypot(y - 122.0) - 48.0
        }
    };
    let bend_left = |x: f32, y: f32| {
        if x > 96.0 {
            if y < 133.0 { 96.0 - y } else { y - 170.0 }
        } else {
            (x - 96.0).hypot(y - 133.0) - 37.0
        }
    };
    let within = |x: f32, from: f32, to: f32| (from - x).max(x - to).max(0.0);
    let lead = |x: f32, y: f32| {
        bend_right(x, y).abs()
            + if y < 122.0 {
                within(x, 40.0, 400.0)
            } else {
                within(x, 268.0, 400.0)
            } * 3.0
    };
    let tube = |x: f32, y: f32| {
        bend_left(x, y).abs()
            + if y < 133.0 {
                within(x, 20.0, 330.0)
            } else {
                within(x, 20.0, 190.0)
            } * 3.0
    };
    col = shade(col, lead(x - 6.0, y - 10.0) - 7.0);
    col = shade(col, tube(x - 6.0, y - 10.0) - 8.0);
    let flare = |x: f32| {
        8.0 + 9.0 * ((x - 250.0) / 170.0).clamp(0.0, 1.0)
            + 45.0 * ((x - 250.0) / 178.0).clamp(0.0, 1.0).powi(6)
    };
    let bell = |x: f32, y: f32| {
        ((y - 96.0).abs() - flare(x))
            .max((250.0 - x) * 2.0)
            .max(x - 428.0)
    };
    col = shade(col, bell(x - 6.0, y - 12.0));

    // The light comes from above, also on the way around the bends.
    let q = bend_right(x, y);
    col = mix(
        col,
        pipe(q / 7.0 * ((y - 122.0) / 48.0).clamp(-1.0, 1.0)),
        inside(lead(x, y) - 7.0),
    );
    // Slide rings.
    for rx in [306.0, 322.0] {
        for ry in [74.0, 170.0] {
            let side = (y - ry) / 9.5;
            col = mix(
                col,
                lit(
                    mix(
                        c(0x9A9CA6),
                        c(0xFFFFFF),
                        (-((side + 0.4) / 0.3).powi(2)).exp(),
                    ),
                    1.0,
                ),
                inside((x - rx).abs() - 3.0) * inside((y - ry).abs() - 9.5),
            );
        }
    }
    // Mouthpiece, silver.
    let cup = 6.0 + 9.0 * step(34.0, 14.0, x) + 2.0 * inside((x - 13.0).abs() - 3.0);
    let silver = |side: f32| {
        mix(
            mix(c(0xE9EAF0), c(0x6E717C), step(-0.3, 1.0, side)),
            c(0xFFFFFF),
            0.9 * (-((side + 0.45) / 0.2).powi(2)).exp(),
        )
    };
    col = mix(
        col,
        silver((y - 74.0) / cup),
        inside((y - 74.0).abs() - cup) * inside(10.0 - x) * inside(x - 58.0),
    );

    let q = bend_left(x, y);
    col = mix(
        col,
        pipe(q / 8.0 * ((y - 133.0) / 37.0).clamp(-1.0, 1.0)),
        inside(tube(x, y) - 8.0),
    );

    // Valves behind the bell pipe.
    for vx in VALVES {
        let side = (x - vx) / 15.0;
        let d = |o: f32| rounded(x - o, y - o, vx - 15.0, 62.0, vx + 15.0, 214.0, 3.0);
        col = mix(col, c(0x2A1503), 0.45 * soft(d(5.0), 5.0));
        // Stem and pearl button.
        let press = if down { 19.0 } else { 0.0 };
        col = mix(
            col,
            silver((x - vx) / 4.0),
            inside((x - vx).abs() - 4.0) * inside(30.0 + press - y) * inside(y - 64.0),
        );
        let cap = rounded(x, y, vx - 14.0, 18.0 + press, vx + 14.0, 32.0 + press, 6.0);
        let pearl = mix(
            c(0xFFFDF4),
            c(0xC9BFD6),
            step(18.0, 34.0, y - press) + 0.3 * cloud(x / 7.0, y / 7.0),
        );
        col = mix(col, c(0x4A2F0A), 0.7 * inside(cap - 1.6));
        col = mix(col, pearl, inside(cap));
        let mut body = pipe(side);
        for (at, w) in [(66.0, 5.0), (122.0, 1.5), (152.0, 1.5), (206.0, 9.0)] {
            let ring = mix(pipe(side), silver(side), if w > 4.0 { 0.75 } else { 0.0 });
            body = mix(
                body,
                lit(ring, if w > 4.0 { 1.0 } else { 0.6 }),
                inside((y - at).abs() - w),
            );
        }
        col = mix(col, body, inside(d(0.0)));
    }
    // Bell pipe and bell in front.
    if (150.0..335.0).contains(&x) {
        col = mix(
            col,
            c(0x3A2005),
            0.5 * soft((y - 101.0).abs() - 8.0, 4.0) * inside(170.0 - x),
        );
        col = mix(col, pipe((y - 96.0) / 8.0), inside((y - 96.0).abs() - 8.0));
    }
    let d = bell(x, y);
    let side = ((y - 96.0) / flare(x)).clamp(-1.0, 1.0);
    let mut brass = pipe(side);
    brass = mix(brass, c(0xFFF3C4), 0.8 * inside((x - 425.0).abs() - 2.6));
    brass = lit(
        brass,
        1.0 - 0.25 * step(395.0, 422.0, x) * step(-0.2, 0.9, side),
    );
    col = mix(col, brass, inside(d) * inside(250.0 - x));

    // Buttons: domes in the colours of the notes.
    let i = ((x / NOTE_PITCH) as usize).min(NOTES - 1);
    let (dx, dy) = (x - NOTE_PITCH * (i as f32 + 0.5), y - 308.0);
    let far = dx.hypot(dy);
    let color = NOTE_COLORS[[0, 1, 2, 4, 5, 6][i]];
    if y > BUTTONS_TOP as f32 {
        col = mix(
            col,
            c(0x070B22),
            0.55 * soft(dx.hypot(dy - 7.0) - 34.0, 7.0),
        );
        let rim = lit(c(0xE9C25A), 0.85 - 0.35 * (dx + dy) / 34.0);
        col = mix(col, rim, inside(far - 34.0));
        col = mix(col, lit(color, 0.35), inside(far - 29.5));
        let (size, dy2) = if down {
            (27.0, dy - 1.0)
        } else {
            (29.0, dy + 3.0)
        };
        let q = dx.hypot(dy2) / size;
        let nz = (1.0 - q * q).max(0.0).sqrt();
        let light = 0.62 + 0.5 * (-0.4 * dx / size - 0.6 * dy2 / size + 0.55 * nz);
        let mut top = lit(color, light);
        top = mix(
            top,
            c(0xFFFFFF),
            0.75 * step(
                0.42,
                0.1,
                (dx / size + 0.32).hypot((dy2 / size + 0.45) * 1.5),
            ),
        );
        if down {
            // Lit up from inside.
            top = mix(top, c(0xFFFFE6), 0.62 * step(1.0, 0.1, q));
        }
        col = mix(col, top, inside((q - 1.0) * size));
        if down {
            let glow = (-((far - 34.0) / 6.0).max(0.0).powi(2)).exp() * inside(33.0 - far);
            col = mix(col, mix(color, c(0xFFFFFF), 0.5), 0.8 * glow);
        }
    }
    col
}

fn harp(x: f32, y: f32) -> Rgb {
    // Sunrise over soft hills.
    let sun = ((x - 300.0) / 1.0).hypot(y - 190.0);
    let mut col = mix(
        c(0x86C9D8),
        c(0xFFE9C2),
        step(0.0, 260.0, y + 14.0 * cloud(x / 110.0, y / 30.0)),
    );
    col = mix(col, c(0xFFFBE4), 0.6 * step(150.0, 20.0, sun));
    for (base, high, wide, color) in [
        (262.0, 26.0, 97.0, c(0x9CCB9B)),
        (300.0, 22.0, 71.0, c(0x6FB184)),
        (338.0, 14.0, 53.0, c(0x4A9670)),
    ] {
        let edge = base - high * (x / wide + base).sin() - 5.0 * cloud(x / 24.0, base);
        col = mix(
            col,
            lit(
                mix(color, c(0xFFF3C8), 0.35 * step(40.0, 0.0, y - edge)),
                0.97 + 0.08 * noise(x / 3.0, y / 3.0),
            ),
            inside(edge - y),
        );
    }

    // Distance to the frame: pillar, neck and soundbox.
    let gold = |side: f32, x: f32, y: f32| {
        let base = lit(
            wood(x, y, c(0xE0A44A), c(0xB57A28), 10.0),
            1.12 - 0.62 * (side + 0.3).powi(2),
        );
        mix(
            base,
            c(0xFFF6D6),
            0.6 * (-((side + 0.45) / 0.16).powi(2)).exp(),
        )
    };
    let neck_at = |x: f32| harp_ends(x).0 - 15.0;
    let board_at = |x: f32| harp_ends(x).1 + 15.0;
    let pillar_at = |y: f32| 30.0 - 7.0 * ((y - 180.0) / 160.0 * 1.5).cos();
    let pillar = |x: f32, y: f32| {
        ((x - pillar_at(y)).abs() - 13.0)
            .max(20.0 - y)
            .max(y - 356.0)
    };
    let slope = |f: &dyn Fn(f32) -> f32, x: f32| ((f(x + 1.0) - f(x - 1.0)) / 2.0).hypot(1.0);
    let neck = |x: f32, y: f32| {
        ((y - neck_at(x)).abs() / slope(&neck_at, x) - 13.0)
            .max(24.0 - x)
            .max(x - 430.0)
    };
    let board =
        |x: f32, y: f32| ((y - board_at(x)) / slope(&board_at, x)).abs() - (22.0 - 0.018 * x);
    let board = |x: f32, y: f32| board(x, y).max(20.0 - x).max(x - 432.0);
    // The end that rests on the harpist's shoulder.
    let (sx, sy0, sy1) = (424.0, harp_ends(424.0).0 - 15.0, harp_ends(424.0).1 + 15.0);
    let shoulder = |x: f32, y: f32| {
        ((x - sx).abs() - 12.0)
            .max(sy0 - 12.0 - y)
            .max(y - sy1 - 12.0)
    };
    let all = |x: f32, y: f32| {
        pillar(x, y)
            .min(neck(x, y))
            .min(board(x, y))
            .min(shoulder(x, y))
    };
    col = mix(col, c(0x2F4A3A), 0.42 * soft(all(x - 6.0, y - 9.0), 7.0));
    col = mix(col, gold((x - sx) / 12.0, y, x), inside(shoulder(x, y)));
    let side = (y - board_at(x)) / slope(&board_at, x) / 20.0;
    let mut box_ = gold(side, x, y);
    box_ = mix(
        box_,
        c(0x7A4A16),
        0.8 * inside(((side + 0.55).abs() - 0.07) * 20.0),
    );
    col = mix(col, box_, inside(board(x, y)));
    let mut post = gold((x - pillar_at(y)) / 13.0, y, x);
    // Carved rings and a scroll at the top.
    for at in [44.0, 52.0, 316.0, 324.0] {
        post = mix(post, c(0x7A4A16), 0.7 * inside((y - at).abs() - 1.4));
    }
    col = mix(col, post, inside(pillar(x, y)));
    col = mix(
        col,
        gold((y - neck_at(x)) / slope(&neck_at, x) / 13.0, x, y),
        inside(neck(x, y)),
    );
    let scroll = (x - 32.0).hypot(y - 30.0);
    col = mix(
        col,
        gold((scroll - 12.0) / 14.0, x, y),
        inside(scroll - 24.0),
    );
    col = mix(col, c(0x7A4A16), 0.75 * inside((scroll - 14.0).abs() - 1.6));
    col = dome(col, x - 32.0, y - 30.0, 7.0, c(0xFFE9A6));
    // Pegs above and eyelets below each string.
    for i in 0..HARP_STRINGS {
        let at = harp_string(i);
        let (top, bottom) = harp_ends(at);
        col = dome(col, x - at, y - top + 10.0, 5.5, c(0xF0F1F5));
        col = dome(col, x - at, y - bottom - 3.0, 3.6, c(0xFFF3CF));
    }
    col
}

fn save(name: &str, (width, height): (usize, usize), f: impl Fn(f32, f32) -> [f32; 4]) {
    const FINE: usize = 3;
    let mut data = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        for x in 0..width {
            let mut sum = [0.0f32; 4];
            for i in 0..FINE * FINE {
                let at = |i: usize| (i as f32 + 0.5) / FINE as f32;
                let [r, g, b, a] = f(x as f32 + at(i % FINE), y as f32 + at(i / FINE));
                for (s, v) in sum.iter_mut().zip([r * a, g * a, b * a, a]) {
                    *s += v;
                }
            }
            let a = sum[3].max(1e-6);
            let n = (FINE * FINE) as f32;
            data.extend(
                [sum[0] / a, sum[1] / a, sum[2] / a, sum[3] / n]
                    .map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8),
            );
        }
    }
    let file = File::create(format!("assets/pictures/{name}.png")).unwrap();
    let mut png = png::Encoder::new(BufWriter::new(file), width as u32, height as u32);
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    png.set_compression(png::Compression::High);
    png.write_header().unwrap().write_image_data(&data).unwrap();
}

fn main() {
    let solid = |[r, g, b]: Rgb| [r, g, b, 1.0];
    let screen = (LONG, SHORT);
    save("piano-up", screen, |x, y| solid(piano(x, y, false)));
    save("piano-down", screen, |x, y| solid(piano(x, y, true)));
    save("xylophone", screen, |x, y| solid(xylophone(x, y, true)));
    save("xylophone-frame", screen, |x, y| {
        solid(xylophone(x, y, false))
    });
    save("guitar", screen, |x, y| solid(guitar(x, y)));
    save("bass", screen, |x, y| solid(bass(x, y)));
    save("maracas", screen, |x, y| solid(blanket(x, y)));
    save("drums-frame", screen, |x, y| solid(drums(x, y, false)));
    save("drums", screen, |x, y| solid(drums(x, y, true)));
    save("bells-frame", screen, |x, y| solid(bells(x, y, false)));
    save("bells", screen, |x, y| solid(bells(x, y, true)));
    save("trumpet-up", screen, |x, y| solid(trumpet(x, y, false)));
    save("trumpet-down", screen, |x, y| solid(trumpet(x, y, true)));
    save("harp", screen, |x, y| solid(harp(x, y)));
    save("bongos-frame", screen, |x, y| solid(bongos(x, y, false)));
    save("bongos", screen, |x, y| solid(bongos(x, y, true)));
    save("handpan-frame", screen, |x, y| solid(handpan(x, y, false)));
    save("handpan", screen, |x, y| solid(handpan(x, y, true)));
    let maracas = (MARACA_WIDTH, MARACA_HEIGHT);
    save("maraca-left", maracas, |x, y| {
        maraca(x, y, c(0xD8262C), c(0x1F6FB5))
    });
    save("maraca-right", maracas, |x, y| {
        maraca(x, y, c(0x1E9A56), c(0xE8762B))
    });
}
