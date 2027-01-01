//! Line icons drawn from `app/assets/icons.json` (Feather geometry on a 24 px grid).
//!
//! The bundled Noto subsets carry no geometric symbols, so a text glyph such as `▤` renders
//! as an empty box on a clean Windows install. Every ornament in the UI therefore comes from
//! these stroked paths instead: one source (`icons.json`, exported by the design side), one
//! parser here, no font dependency.
//!
//! The paths are parsed once into [`Cmd`] values and rebuilt per frame; an icon is a handful
//! of segments, so the per-frame cost stays below the text it replaces.

use std::collections::HashMap;
use std::sync::OnceLock;

use gpui::prelude::*;
use gpui::{IntoElement, PathBuilder, Pixels, Point, Rgba, canvas, div, point, px};
use serde_json::Value;

const ICON_JSON: &str = include_str!("../../assets/icons.json");
/// Coordinate space of the exported paths.
const GRID: f32 = 24.0;

/// One absolute path command, in the 24 px grid.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Cmd {
    Move(f32, f32),
    Line(f32, f32),
    Cubic(f32, f32, f32, f32, f32, f32),
    Quad(f32, f32, f32, f32),
    Arc {
        rx: f32,
        ry: f32,
        rotation: f32,
        large: bool,
        sweep: bool,
        x: f32,
        y: f32,
    },
    Close,
}

impl Cmd {
    fn apply(self, builder: &mut PathBuilder) {
        match self {
            Cmd::Move(x, y) => builder.move_to(point(px(x), px(y))),
            Cmd::Line(x, y) => builder.line_to(point(px(x), px(y))),
            Cmd::Cubic(x1, y1, x2, y2, x, y) => builder.cubic_bezier_to(
                point(px(x), px(y)),
                point(px(x1), px(y1)),
                point(px(x2), px(y2)),
            ),
            Cmd::Quad(x1, y1, x, y) => builder.curve_to(point(px(x), px(y)), point(px(x1), px(y1))),
            Cmd::Arc {
                rx,
                ry,
                rotation,
                large,
                sweep,
                x,
                y,
            } => builder.arc_to(
                point(px(rx), px(ry)),
                px(rotation),
                large,
                sweep,
                point(px(x), px(y)),
            ),
            Cmd::Close => builder.close(),
        }
    }
}

struct IconDef {
    stroke: f32,
    subpaths: Vec<Vec<Cmd>>,
}

fn table() -> &'static HashMap<String, IconDef> {
    static TABLE: OnceLock<HashMap<String, IconDef>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let root: Value = serde_json::from_str(ICON_JSON).expect("icons.json is valid JSON");
        let stroke = root
            .get("strokeWidth")
            .and_then(Value::as_f64)
            .unwrap_or(1.6) as f32;
        let icons = root
            .get("icons")
            .and_then(Value::as_object)
            .expect("icons.json has icons");
        let mut out = HashMap::with_capacity(icons.len());
        for (name, value) in icons {
            let data: Vec<&str> = match value {
                Value::String(one) => vec![one.as_str()],
                Value::Array(list) => list.iter().filter_map(Value::as_str).collect(),
                _ => continue,
            };
            let subpaths = data
                .iter()
                .map(|one| parse_path(one).unwrap_or_else(|e| panic!("icon `{name}`: {e}")))
                .collect();
            out.insert(name.clone(), IconDef { stroke, subpaths });
        }
        out
    })
}

/// Every icon name in `icons.json`, sorted, so tests can walk the table.
#[cfg(test)]
pub fn names() -> Vec<&'static str> {
    let mut list: Vec<&'static str> = table().keys().map(|k| k.as_str()).collect();
    list.sort_unstable();
    list
}

/// Paint one icon into a `size` square, stroked in `color`.
///
/// `name` must exist in `icons.json`; a missing name draws nothing rather than a wrong shape.
pub fn icon(name: &'static str, size: f32, color: Rgba) -> impl IntoElement {
    div().w(px(size)).h(px(size)).flex_none().child(canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            if let Some(path) = build(name, bounds.size.width.into(), bounds.origin) {
                window.paint_path(path, color);
            }
        },
    ))
}

fn build(name: &str, size: f32, origin: Point<Pixels>) -> Option<gpui::Path> {
    let def = table().get(name)?;
    let scale = size / GRID;
    let mut builder = PathBuilder::stroke(px(def.stroke * scale));
    for subpath in &def.subpaths {
        for cmd in subpath {
            cmd.apply(&mut builder);
        }
    }
    builder.scale(scale);
    builder.translate(origin);
    builder.build().ok()
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Tok {
    Cmd(char),
    Num(f32),
}

fn tokenize(data: &str) -> Result<Vec<Tok>, String> {
    let mut out = Vec::new();
    let mut buffer = String::new();
    let flush = |buffer: &mut String, out: &mut Vec<Tok>| -> Result<(), String> {
        if buffer.is_empty() {
            return Ok(());
        }
        let value: f32 = buffer
            .parse()
            .map_err(|_| format!("bad number `{buffer}`"))?;
        out.push(Tok::Num(value));
        buffer.clear();
        Ok(())
    };
    for ch in data.chars() {
        if ch.is_ascii_alphabetic() {
            flush(&mut buffer, &mut out)?;
            out.push(Tok::Cmd(ch));
        } else if ch.is_ascii_digit() || ch == '.' {
            // A second decimal point opens the next number: SVG allows `1.05.06` for
            // `1.05 .06`, and the exported Feather paths rely on that shorthand.
            if ch == '.' && buffer.contains('.') {
                flush(&mut buffer, &mut out)?;
            }
            buffer.push(ch);
        } else if ch == '-' || ch == '+' {
            // A sign starts a new number unless it belongs to an exponent.
            if !buffer.is_empty() && !buffer.ends_with(['e', 'E']) {
                flush(&mut buffer, &mut out)?;
            }
            buffer.push(ch);
        } else if ch.is_whitespace() || ch == ',' {
            flush(&mut buffer, &mut out)?;
        } else {
            return Err(format!("unexpected character {ch:?}"));
        }
    }
    flush(&mut buffer, &mut out)?;
    Ok(out)
}

fn take(tokens: &[Tok], at: &mut usize, count: usize) -> Result<Vec<f32>, String> {
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        match tokens.get(*at) {
            Some(Tok::Num(value)) => {
                out.push(*value);
                *at += 1;
            }
            _ => return Err("command is missing numbers".to_string()),
        }
    }
    Ok(out)
}

fn parse_path(data: &str) -> Result<Vec<Cmd>, String> {
    let tokens = tokenize(data)?;
    let mut out: Vec<Cmd> = Vec::new();
    let mut at = 0usize;
    let (mut cx, mut cy) = (0.0f32, 0.0f32);
    let (mut sx, mut sy) = (0.0f32, 0.0f32);
    // Last control point, kept for the reflected variants `S` and `T`.
    let (mut lcx, mut lcy) = (0.0f32, 0.0f32);
    let mut last = ' ';
    let mut cmd: Option<char> = None;
    while at < tokens.len() {
        if let Tok::Cmd(letter) = tokens[at] {
            cmd = Some(letter);
            at += 1;
        }
        let letter = cmd.ok_or_else(|| "path must open with a command".to_string())?;
        let was_last = last;
        match letter {
            'M' | 'm' => {
                let v = take(&tokens, &mut at, 2)?;
                let (x, y) = if letter == 'M' {
                    (v[0], v[1])
                } else {
                    (cx + v[0], cy + v[1])
                };
                out.push(Cmd::Move(x, y));
                sx = x;
                sy = y;
                cx = x;
                cy = y;
                // Further pairs are implicit line-to commands.
                cmd = Some(if letter == 'M' { 'L' } else { 'l' });
                last = letter;
            }
            'L' | 'l' => {
                let v = take(&tokens, &mut at, 2)?;
                let (x, y) = if letter == 'L' {
                    (v[0], v[1])
                } else {
                    (cx + v[0], cy + v[1])
                };
                out.push(Cmd::Line(x, y));
                cx = x;
                cy = y;
                last = letter;
            }
            'H' | 'h' => {
                let v = take(&tokens, &mut at, 1)?;
                let x = if letter == 'H' { v[0] } else { cx + v[0] };
                out.push(Cmd::Line(x, cy));
                cx = x;
                last = letter;
            }
            'V' | 'v' => {
                let v = take(&tokens, &mut at, 1)?;
                let y = if letter == 'V' { v[0] } else { cy + v[0] };
                out.push(Cmd::Line(cx, y));
                cy = y;
                last = letter;
            }
            'C' | 'c' => {
                let v = take(&tokens, &mut at, 6)?;
                let (x1, y1, x2, y2, x, y) = if letter == 'C' {
                    (v[0], v[1], v[2], v[3], v[4], v[5])
                } else {
                    (
                        cx + v[0],
                        cy + v[1],
                        cx + v[2],
                        cy + v[3],
                        cx + v[4],
                        cy + v[5],
                    )
                };
                out.push(Cmd::Cubic(x1, y1, x2, y2, x, y));
                lcx = x2;
                lcy = y2;
                cx = x;
                cy = y;
                last = letter;
            }
            'S' | 's' => {
                let v = take(&tokens, &mut at, 4)?;
                let (x2, y2, x, y) = if letter == 'S' {
                    (v[0], v[1], v[2], v[3])
                } else {
                    (cx + v[0], cy + v[1], cx + v[2], cy + v[3])
                };
                let (x1, y1) = if matches!(was_last, 'C' | 'c' | 'S' | 's') {
                    (2.0 * cx - lcx, 2.0 * cy - lcy)
                } else {
                    (cx, cy)
                };
                out.push(Cmd::Cubic(x1, y1, x2, y2, x, y));
                lcx = x2;
                lcy = y2;
                cx = x;
                cy = y;
                last = letter;
            }
            'Q' | 'q' => {
                let v = take(&tokens, &mut at, 4)?;
                let (x1, y1, x, y) = if letter == 'Q' {
                    (v[0], v[1], v[2], v[3])
                } else {
                    (cx + v[0], cy + v[1], cx + v[2], cy + v[3])
                };
                out.push(Cmd::Quad(x1, y1, x, y));
                lcx = x1;
                lcy = y1;
                cx = x;
                cy = y;
                last = letter;
            }
            'T' | 't' => {
                let v = take(&tokens, &mut at, 2)?;
                let (x, y) = if letter == 'T' {
                    (v[0], v[1])
                } else {
                    (cx + v[0], cy + v[1])
                };
                let (x1, y1) = if matches!(was_last, 'Q' | 'q' | 'T' | 't') {
                    (2.0 * cx - lcx, 2.0 * cy - lcy)
                } else {
                    (cx, cy)
                };
                out.push(Cmd::Quad(x1, y1, x, y));
                lcx = x1;
                lcy = y1;
                cx = x;
                cy = y;
                last = letter;
            }
            'A' | 'a' => {
                let v = take(&tokens, &mut at, 7)?;
                let (x, y) = if letter == 'A' {
                    (v[5], v[6])
                } else {
                    (cx + v[5], cy + v[6])
                };
                out.push(Cmd::Arc {
                    rx: v[0].abs(),
                    ry: v[1].abs(),
                    rotation: v[2],
                    large: v[3] != 0.0,
                    sweep: v[4] != 0.0,
                    x,
                    y,
                });
                cx = x;
                cy = y;
                last = letter;
            }
            'Z' | 'z' => {
                out.push(Cmd::Close);
                cx = sx;
                cy = sy;
                last = letter;
                cmd = None;
            }
            other => return Err(format!("unsupported command {other:?}")),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_parses_into_drawable_subpaths() {
        for name in names() {
            let def = table().get(name).expect("icon is in the table");
            assert!(!def.subpaths.is_empty(), "{name} has no subpaths");
            for subpath in &def.subpaths {
                assert!(
                    subpath.len() >= 2,
                    "{name} has a subpath shorter than two commands"
                );
                assert!(
                    matches!(subpath[0], Cmd::Move(..)),
                    "{name} does not start with a move"
                );
            }
        }
    }

    #[test]
    fn uppercase_and_lowercase_forms_agree() {
        let upper = parse_path("M12 3 L12 21 M4 12 L20 12").expect("absolute path parses");
        let lower = parse_path("m12 3 l0 18 m-8 -9 l16 0").expect("relative path parses");
        assert_eq!(upper, lower);
    }

    #[test]
    fn arcs_keep_absolute_endpoints() {
        let parsed = parse_path("M12 3a9 9 0 1 0 0 18a9 9 0 0 0 0-18z").expect("arc path parses");
        assert_eq!(parsed[0], Cmd::Move(12.0, 3.0));
        assert_eq!(
            parsed[1],
            Cmd::Arc {
                rx: 9.0,
                ry: 9.0,
                rotation: 0.0,
                large: true,
                sweep: false,
                x: 12.0,
                y: 21.0
            }
        );
        assert_eq!(parsed.last(), Some(&Cmd::Close));
    }

    #[test]
    fn reflected_controls_mirror_the_previous_curve() {
        let parsed = parse_path("M0 0 C0 10 10 10 10 0 S20 -10 20 0").expect("smooth path parses");
        match parsed[2] {
            Cmd::Cubic(x1, y1, _, _, _, _) => {
                assert_eq!((x1, y1), (10.0, -10.0));
            }
            other => panic!("expected a cubic after S, got {other:?}"),
        }
    }

    #[test]
    fn category_icons_exist() {
        for category in crate::data::CATEGORIES {
            assert!(
                table().contains_key(category.icon),
                "category `{}` names unknown icon `{}`",
                category.key,
                category.icon
            );
        }
    }
}
