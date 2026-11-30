// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

use super::*;
use tomori_protocol::chart::{AxisLabel, Reference, Series, Shade, ValueAxis};

const AREA: Area = Area {
    x: 0.0,
    y: 36.0,
    width: 306.0,
    height: 132.0,
};

/// The strokes of `drawing`: each one's ends, width and colour.
fn strokes(drawing: &Drawing) -> Vec<([f32; 2], [f32; 2], f32, Rgba)> {
    drawing
        .shapes
        .iter()
        .filter_map(|shape| match *shape {
            Shape::Stroke {
                from,
                to,
                width,
                color,
            } => Some((from, to, width, color)),
            _ => None,
        })
        .collect()
}

fn quads(drawing: &Drawing) -> Vec<([[f32; 2]; 4], Rgba)> {
    drawing
        .shapes
        .iter()
        .filter_map(|shape| match *shape {
            Shape::Quad { corners, color } => Some((corners, color)),
            _ => None,
        })
        .collect()
}

fn dots(drawing: &Drawing) -> Vec<([f32; 2], f32, Rgba)> {
    drawing
        .shapes
        .iter()
        .filter_map(|shape| match *shape {
            Shape::Dot {
                centre,
                radius,
                color,
            } => Some((centre, radius, color)),
            _ => None,
        })
        .collect()
}

fn fills(drawing: &Drawing, color: Rgba) -> Vec<(f32, f32, f32, f32)> {
    drawing
        .shapes
        .iter()
        .filter_map(|shape| match *shape {
            Shape::Fill {
                x,
                y,
                width,
                height,
                color: filled,
            } if filled == color => Some((x, y, width, height)),
            _ => None,
        })
        .collect()
}

fn texts(drawing: &Drawing) -> Vec<String> {
    drawing
        .labels
        .iter()
        .map(|label| crate::ui_text::plain(&label.cells))
        .collect()
}

/// The plot's top, bottom, left and right, as its backing, the first shape, covers it.
fn plot(drawing: &Drawing) -> (f32, f32, f32, f32) {
    let Shape::Fill {
        x,
        y,
        width,
        height,
        ..
    } = drawing.shapes[0]
    else {
        unreachable!("the plot's backing comes first")
    };
    (y, y + height, x, x + width)
}

/// Every coordinate of every shape and label of `drawing`, which must all be finite.
fn finite(drawing: &Drawing) -> bool {
    let mut pieces = Vec::new();
    for shape in &drawing.shapes {
        shape.pieces(&mut pieces);
    }
    pieces
        .iter()
        .flat_map(|piece| piece.corners)
        .flatten()
        .chain(drawing.labels.iter().flat_map(|label| [label.x, label.y]))
        .all(f32::is_finite)
}

/// How many pieces draw `drawing`'s shapes.
fn pieces(drawing: &Drawing) -> usize {
    let mut pieces = Vec::new();
    for shape in &drawing.shapes {
        shape.pieces(&mut pieces);
    }
    pieces.len()
}

fn line(values: Vec<Option<f32>>) -> Series {
    Series::new("a", Colour::Teal, SeriesStyle::Line, values)
}

#[test]
fn values_are_said_briefly_and_scales_are_round() {
    for (value, said) in [
        (1.0e15, "1000T"),
        (1.5e12, "1.5T"),
        (1.5e10, "15B"),
        (4.0e8, "400M"),
        (1.5e8, "150M"),
        (1.284e8, "128M"),
        (2.5e7, "25M"),
        (4.2e6, "4.2M"),
        (-3.0e9, "-3.0B"),
        (9_960.0, "10k"),
        (12_345.0, "12k"),
        (2_840.0, "2.8k"),
        (-1_500.0, "-1.5k"),
        (120.0, "120"),
        (2.0, "2"),
        (1.25, "1.2"),
        (0.25, "0.25"),
    ] {
        assert_eq!(brief(value), said, "{value}");
    }
    assert_eq!(nice(1.3), 1.5);
    assert_eq!(nice(7.0), 8.0);
    assert_eq!(nice(9.5), 10.0);
    assert_eq!(nice(1.0), 1.0);
    assert_eq!(nice(0.0), 1.0);
    assert_eq!(nice(f32::NAN), 1.0);
    assert_eq!(tone(Tone::Neutral), DIM);
    assert_ne!(tone(Tone::Good), tone(Tone::Bad));
    assert_ne!(tone(Tone::Warn), DIM);
    assert_eq!(ink(Colour::White, 0.5)[3], 0.5);
}

#[test]
fn a_chart_s_range_is_fixed_where_its_axis_says_and_otherwise_round_above_what_it_shows() {
    assert_eq!(range(&fixtures::pressure()), (0.0, 2.0));
    assert_eq!(range(&fixtures::unmeasured()), (0.0, 1.5));
    assert_eq!(range(&fixtures::provisioning()), (0.0, 10.0));
    assert_eq!(range(&fixtures::sampler()), (-1.0, 3.0));
    let fixed = Chart::new(2).with_axis(ValueAxis::new(Some(-5.0), Some(5.0), ""));
    assert_eq!(range(&fixed), (-5.0, 5.0));
    assert_eq!(range(&Chart::new(2)), (0.0, 1.0));
    let high = Chart::new(2)
        .with_series(line(vec![Some(1.0), Some(2.0)]))
        .with_axis(ValueAxis::new(Some(3.0), None, ""));
    assert_eq!(range(&high), (3.0, 4.0));
    // Ends the same, or the wrong way round, a tenth of the lowest's size, or 1, apart, even at the greatest values.
    let mut upside = Chart::new(2);
    upside.axis = ValueAxis::new(Some(2.0), Some(1.0), "");
    assert_eq!(range(&upside), (2.0, 3.0));
    upside.axis = ValueAxis::new(Some(1.0e15), Some(1.0e15), "");
    assert_eq!(range(&upside), (1.0e15, 1.1e15));
    // Values beyond what a chart holds are held to it, so the range is finite.
    let wild = Chart::new(2).with_series(line(vec![Some(3.0e38), Some(-3.0e38)]));
    let (low, high) = range(&wild);
    assert!(low == -CHART_MAGNITUDE && high.is_finite() && high > low);
    let flat = Chart::new(3).with_series(line(vec![Some(5.0); 3]));
    assert_eq!(range(&flat), (0.0, 5.0));
}

#[test]
fn a_chart_is_drawn_without_trusting_it_bounded_whatever_a_server_sends() {
    // Enormous counts and strings, and values beyond any a chart holds, draw a bounded number of pieces, quickly.
    let mut hostile = Chart::new(u32::MAX);
    for _ in 0..50 {
        hostile = hostile
            .with_series(
                line(
                    (0..10_000)
                        .map(|index| Some(if index % 2 == 0 { 3.0e38 } else { -3.0e38 }))
                        .collect(),
                )
                .with_breaks((0..10_000).collect())
                .with_width(f32::INFINITY),
            )
            .with_reference(Reference::new(
                f32::INFINITY,
                "r".repeat(10_000),
                Colour::Red,
            ))
            .with_shade(Shade::new(
                Edge::Series { index: 0 },
                Edge::Series { index: 1 },
                false,
                Colour::Red,
            ));
    }
    hostile.labels = (0..10_000)
        .map(|at| AxisLabel::new(at, "x".repeat(1_000)))
        .collect();
    hostile.axis = ValueAxis::new(Some(f32::NEG_INFINITY), Some(f32::NAN), "u".repeat(1_000));
    hostile.badge = Some(Note::new("b".repeat(10_000), Tone::Bad));
    hostile.status = Some(Note::new("s".repeat(10_000), Tone::Warn));
    let held = bounded(&hostile);
    assert_eq!(held.points, CHART_POINTS);
    assert_eq!(held.series.len(), CHART_SERIES);
    assert!(
        held.series
            .iter()
            .all(|series| series.values.len() == CHART_POINTS as usize
                && series.breaks.len() == CHART_POINTS as usize
                && series.width.is_none())
    );
    assert!(
        held.series[0]
            .values
            .iter()
            .flatten()
            .all(|value| value.abs() <= CHART_MAGNITUDE)
    );
    assert_eq!(
        (held.references.len(), held.shades.len(), held.labels.len()),
        (4, 4, 8)
    );
    assert_eq!(held.references[0].value, CHART_MAGNITUDE);
    assert_eq!(
        held.references[0].label.chars().count(),
        CHART_NAME_CHARS + 1
    );
    assert_eq!(held.axis.min, Some(-CHART_MAGNITUDE));
    assert_eq!(held.axis.max, None);
    assert_eq!(
        held.badge.as_ref().unwrap().text.chars().count(),
        CHART_NAME_CHARS + 1
    );
    assert_eq!(
        held.status.as_ref().unwrap().text.chars().count(),
        CHART_STATUS_CHARS + 1
    );
    assert_eq!(bounded(&Chart::new(0)).points, 2);
    let started = std::time::Instant::now();
    let drawing = draw(&hostile, AREA);
    assert!(started.elapsed() < std::time::Duration::from_secs(1));
    assert!(finite(&drawing));
    assert!(pieces(&drawing) < 2_500, "{}", pieces(&drawing));
    let legend = legend(&hostile, 34);
    assert!(legend.len() <= LEGEND_ROWS && legend.iter().all(|row| row.len() <= 34));
}

#[test]
fn the_largest_charts_are_drawn_in_a_bounded_number_of_pieces() {
    for chart in [fixtures::largest(false), fixtures::largest(true)] {
        let drawing = draw(&chart, AREA);
        // Each series' line and dashes, as many in all for eight series as for four, the fills together, the reference
        // lines' dashes, the dots where lines leave the plot and the rest.
        let most =
            UNSHARED * (2 * LINE_VERTICES + MARKERS) + FILL_QUADS + 4 * REFERENCE_DASHES + 64;
        assert!(pieces(&drawing) <= most, "{} of {most}", pieces(&drawing));
        assert!(finite(&drawing));
    }
    // Lines thinned to their budget keep every swing's extremes: the zigzag reaches the plot's top and bottom.
    let zigzag = Chart::new(CHART_POINTS)
        .with_axis(ValueAxis::new(Some(0.0), Some(1.0), ""))
        .with_series(line(
            (0..CHART_POINTS)
                .map(|index| Some((index % 2) as f32))
                .collect(),
        ));
    let drawing = draw(&zigzag, AREA);
    let (top, bottom, ..) = plot(&drawing);
    let lines: Vec<_> = strokes(&drawing)
        .into_iter()
        .filter(|(.., color)| *color == ink(Colour::Teal, 1.0))
        .collect();
    assert!(lines.len() < LINE_VERTICES);
    let ends: Vec<f32> = lines
        .iter()
        .flat_map(|(from, to, ..)| [from[1], to[1]])
        .collect();
    assert!(
        ends.iter().any(|y| (y - top).abs() < 1.0) && ends.iter().any(|y| (y - bottom).abs() < 1.0)
    );
}

#[test]
fn a_line_breaks_at_every_gap_and_break_never_drawing_a_missing_value_as_zero() {
    let drawing = draw(&fixtures::pressure(), AREA);
    let teal = ink(Colour::Teal, 1.0);
    let mean: Vec<_> = strokes(&drawing)
        .into_iter()
        .filter(|(.., color)| *color == teal)
        .collect();
    // Merged where a point adds nothing, but never across the gap.
    assert!(mean.len() > 20 && mean.len() < 180);
    let (top, bottom, left, right) = plot(&drawing);
    let gap = (
        left + (right - left) * 57.0 / 180.0,
        left + (right - left) * 70.0 / 180.0,
    );
    assert!(
        mean.iter()
            .all(|(from, to, ..)| to[0] <= gap.0 + 2.0 || from[0] >= gap.1 - 2.0)
    );
    assert!(
        mean.iter().all(|(from, to, ..)| from[1] < bottom - 10.0
            && to[1] < bottom - 10.0
            && from[1] > top)
    );
    // Its parts overlap where they meet, by half its width, so that no joint shows a notch.
    let (first, second) = (mean[0], mean[1]);
    assert!(first.1[0] > second.0[0]);
    // A break the series gives ends a run too, its area with it.
    let admitted = draw(&fixtures::admissions(), AREA);
    let blue = ink(Colour::Blue, 1.0);
    let line: Vec<_> = strokes(&admitted)
        .into_iter()
        .filter(|(.., color)| *color == blue)
        .collect();
    let (.., left, right) = plot(&admitted);
    let middle = left + (right - left) * 90.5 / 180.0;
    assert!(
        line.iter()
            .all(|(from, to, ..)| from[0] > middle || to[0] < middle)
    );
    assert!(
        quads(&admitted)
            .iter()
            .all(|(corners, _)| corners[0][0] > middle || corners[1][0] < middle)
    );
}

#[test]
fn a_line_beyond_a_fixed_end_is_clipped_with_a_dot_where_it_leaves() {
    let chart = Chart::new(3)
        .with_axis(ValueAxis::new(Some(0.0), Some(1.0), ""))
        .with_series(line(vec![Some(0.5), Some(3.0), Some(0.5)]));
    let drawing = draw(&chart, AREA);
    let (top, ..) = plot(&drawing);
    let lines = strokes(&drawing)
        .into_iter()
        .filter(|(.., color)| *color == ink(Colour::Teal, 1.0))
        .collect::<Vec<_>>();
    assert_eq!(lines.len(), 2);
    assert!(
        lines
            .iter()
            .all(|(from, to, ..)| from[1] >= top - 1e-3 && to[1] >= top - 1e-3)
    );
    let marks = dots(&drawing);
    assert_eq!(marks.len(), 2);
    assert!(
        marks
            .iter()
            .all(|(centre, ..)| (centre[1] - top).abs() < 1e-3)
    );
    // Wholly beyond, nothing of it is drawn but where it is in range.
    let above = Chart::new(2)
        .with_axis(ValueAxis::new(Some(0.0), Some(1.0), ""))
        .with_series(line(vec![Some(2.0), Some(3.0)]));
    assert!(
        strokes(&draw(&above, AREA))
            .iter()
            .all(|(.., color)| *color != ink(Colour::Teal, 1.0))
    );
    // At most so many dots.
    let swings = Chart::new(64)
        .with_axis(ValueAxis::new(Some(0.0), Some(1.0), ""))
        .with_series(line(
            (0..64)
                .map(|index| Some(if index % 2 == 0 { -1.0 } else { 2.0 }))
                .collect(),
        ));
    assert_eq!(dots(&draw(&swings, AREA)).len(), MARKERS);
    // A level line along the plot's edge, and a lone point beyond it.
    let level = Chart::new(3)
        .with_axis(ValueAxis::new(Some(0.0), Some(1.0), ""))
        .with_series(line(vec![Some(1.0), Some(1.0), None]))
        .with_series(line(vec![None, None, Some(5.0)]))
        .with_series(line(vec![Some(-1.0), Some(-1.0), None]));
    let drawing = draw(&level, AREA);
    assert_eq!(
        strokes(&drawing)
            .iter()
            .filter(|(.., color)| *color == ink(Colour::Teal, 1.0))
            .count(),
        1
    );
    assert!(dots(&drawing).is_empty());
}

#[test]
fn shading_more_steps_than_its_budget_widens_its_steps() {
    let chart = Chart::new(CHART_POINTS)
        .with_series(line(
            (0..CHART_POINTS)
                .map(|index| Some((index % 2) as f32 * 2.0))
                .collect(),
        ))
        .with_series(line(
            (0..CHART_POINTS)
                .map(|index| Some(((index + 1) % 2) as f32 * 2.0))
                .collect(),
        ))
        .with_shade(Shade::new(
            Edge::Series { index: 0 },
            Edge::Series { index: 1 },
            false,
            Colour::Green,
        ));
    let shaded = quads(&draw(&chart, AREA));
    assert!(
        !shaded.is_empty() && shaded.len() <= FILL_QUADS,
        "{}",
        shaded.len()
    );
}

#[test]
fn steps_are_level_then_upright_and_shade_their_gap_level_too() {
    let drawing = draw(&fixtures::provisioning(), AREA);
    let blue = ink(Colour::Blue, 1.0);
    let desired: Vec<_> = strokes(&drawing)
        .into_iter()
        .filter(|(.., color)| *color == blue)
        .collect();
    // Each part level or upright, its ends overlapping by half its width where it meets the next.
    assert!(
        desired
            .iter()
            .all(|(from, to, ..)| (from[0] - to[0]).abs() < 1e-3 || (from[1] - to[1]).abs() < 1e-3)
    );
    assert!(
        desired
            .iter()
            .any(|(from, to, ..)| (from[0] - to[0]).abs() < 1e-3 && from[1] != to[1])
    );
    let amber = ink(Colour::Amber, SHADE_ALPHA);
    let gap: Vec<_> = quads(&drawing)
        .into_iter()
        .filter(|(_, color)| *color == amber)
        .collect();
    assert!(!gap.is_empty());
    assert!(
        gap.iter()
            .all(|(corners, _)| corners[0][1] == corners[1][1] && corners[2][1] == corners[3][1])
    );
    assert!(texts(&drawing).contains(&" SHORT 3 ".to_owned()));
    assert!(drawing.shapes.iter().any(|shape| matches!(shape, Shape::Rect { outline: Some(_), color, .. } if *color == tone(Tone::Warn))));
}

#[test]
fn dashes_bars_and_lone_points_are_drawn_as_their_series_say() {
    let drawing = draw(&fixtures::sampler(), AREA);
    let teal = ink(Colour::Teal, 1.0);
    let lone: Vec<_> = dots(&drawing)
        .into_iter()
        .filter(|(.., color)| *color == teal)
        .collect();
    assert_eq!(lone.len(), 4);
    assert!(lone.iter().all(|(_, radius, _)| *radius == 1.5));
    let amber = ink(Colour::Amber, 1.0);
    let dashed: Vec<_> = strokes(&drawing)
        .into_iter()
        .filter(|(.., color)| *color == amber)
        .collect();
    assert!(dashed.len() > 20);
    assert!(
        dashed
            .iter()
            .all(|(from, to, ..)| (to[0] - from[0]).abs() <= DASH.0 + 1e-3)
    );
    // The bars: one for each value but the one at zero, within the plot.
    let bars = fills(&drawing, ink(Colour::Rgb([200, 200, 200]), 1.0));
    assert_eq!(bars.len(), 4);
    let (top, bottom, left, right) = plot(&drawing);
    assert!(bars.iter().all(|(x, y, width, height)| *x >= left
        && x + width <= right + 1e-3
        && *y >= top
        && y + height <= bottom + 1e-3));
    // More bars than its budget, a bar for each stretch, as tall as its tallest.
    let many = Chart::new(CHART_POINTS).with_series(Series::new(
        "b",
        Colour::Green,
        SeriesStyle::Bars,
        (0..CHART_POINTS)
            .map(|index| Some(if index == 100 { 9.0 } else { 1.0 }))
            .collect(),
    ));
    let drawing = draw(&many, AREA);
    let bars = fills(&drawing, ink(Colour::Green, 1.0));
    assert_eq!(bars.len(), LINE_VERTICES);
    let (top, ..) = plot(&drawing);
    let (shortest, tallest) = bars.iter().fold((f32::MAX, 0.0_f32), |(least, most), bar| {
        (least.min(bar.3), most.max(bar.3))
    });
    assert!(tallest > 5.0 * shortest && top < bars[0].1);
    // Beyond a fixed end, a bar is held to the plot.
    let tall = Chart::new(2)
        .with_axis(ValueAxis::new(Some(0.0), Some(1.0), ""))
        .with_series(Series::new(
            "b",
            Colour::Green,
            SeriesStyle::Bars,
            vec![Some(5.0), None],
        ));
    let drawing = draw(&tall, AREA);
    let (top, ..) = plot(&drawing);
    assert!((fills(&drawing, ink(Colour::Green, 1.0))[0].1 - top).abs() < 1e-3);
}

#[test]
fn lines_are_merged_thinned_clipped_and_dashed_within_their_bounds() {
    // Points on a straight line are merged away; a corner is kept; a point far off is kept.
    let straight: Vec<[f32; 2]> = (0..10)
        .map(|index| [index as f32, index as f32 * 2.0])
        .collect();
    assert_eq!(simplify(&straight, SIMPLIFY).len(), 2);
    assert_eq!(
        simplify(&[[0.0, 0.0], [5.0, 5.0], [10.0, 0.0]], SIMPLIFY).len(),
        3
    );
    assert_eq!(
        simplify(&[[0.0, 0.0], [0.0, 0.0], [0.0, 3.0], [0.0, 0.0]], SIMPLIFY).len(),
        3
    );
    assert_eq!(simplify(&[[0.0, 0.0]], SIMPLIFY).len(), 1);
    // Thinned, the ends and each stretch's highest and lowest are kept, in order.
    let zigzag: Vec<[f32; 2]> = (0..100)
        .map(|index| [index as f32, (index % 2) as f32 * 10.0])
        .collect();
    let thinned = thin(&zigzag, 20);
    assert!(thinned.len() <= 20);
    assert!(thinned.windows(2).all(|pair| pair[0][0] < pair[1][0]));
    assert_eq!(
        (thinned[0], *thinned.last().unwrap()),
        (zigzag[0], zigzag[99])
    );
    assert_eq!(thin(&zigzag[..5], 20).len(), 5);
    let falling: Vec<[f32; 2]> = (0..50)
        .map(|index| [index as f32, 100.0 - index as f32])
        .collect();
    let thinned = thin(&falling, 10);
    assert!(thinned.windows(2).all(|pair| pair[0][0] < pair[1][0]));
    let level: Vec<[f32; 2]> = (0..50).map(|index| [index as f32, 1.0]).collect();
    assert!(thin(&level, 10).len() <= 10);
    // Clipped to the plot's top and bottom.
    assert_eq!(
        clip([0.0, 5.0], [10.0, 5.0], 0.0, 10.0),
        Some(([0.0, 5.0], [10.0, 5.0], false, false))
    );
    assert_eq!(clip([0.0, -5.0], [10.0, -5.0], 0.0, 10.0), None);
    assert_eq!(clip([0.0, 15.0], [10.0, 15.0], 0.0, 10.0), None);
    assert_eq!(
        clip([0.0, -10.0], [10.0, 20.0], 0.0, 10.0).map(|(from, to, a, b)| (from[1], to[1], a, b)),
        Some((0.0, 10.0, true, true))
    );
    assert_eq!(
        clip([0.0, 20.0], [10.0, -10.0], 0.0, 10.0).map(|(.., a, b)| (a, b)),
        Some((true, true))
    );
    assert_eq!(clip([0.0, -10.0], [1.0, -20.0], 0.0, 10.0), None);
    // Dashes are laid across the plot: an upright part is drawn where it stands in a dash, and not in a gap.
    assert_eq!(
        dashes(
            &[([0.0, 0.0], [5.0, 0.0]), ([5.0, 0.0], [5.0, 5.0])],
            0.0,
            7.0
        ),
        [([0.0, 0.0], [4.0, 0.0])]
    );
    assert_eq!(dashes(&[([2.0, 0.0], [2.0, 5.0])], 0.0, 7.0).len(), 1);
    assert_eq!(dashes(&[([0.0, 0.0], [70.0, 0.0])], 0.0, 7.0).len(), 10);
    assert_eq!(dashes(&[([70.0, 0.0], [0.0, 0.0])], 0.0, 7.0).len(), 10);
    assert!(dashes(&[], 0.0, 7.0).is_empty());
}

#[test]
fn labels_name_the_range_the_references_and_the_axis_without_overlapping() {
    let drawing = draw(&fixtures::pressure(), AREA);
    let said = texts(&drawing);
    for text in ["2", "1", "0", "-15 min", "-5 min", "now"] {
        assert!(said.contains(&text.to_owned()), "{text}: {said:?}");
    }
    assert!(!said.contains(&"-10 min".to_owned()));
    let label = |text: &str| {
        drawing
            .labels
            .iter()
            .find(|label| crate::ui_text::plain(&label.cells) == text)
            .unwrap()
    };
    assert!((label("now").x + label("now").width() - AREA.width).abs() < 3.0);
    let crowded = Chart::new(2)
        .with_series(line(vec![Some(9.5), Some(9.0)]))
        .with_reference(Reference::new(9.9, "limit", Colour::Red).with_dashed(true))
        .with_reference(Reference::new(20.0, "beyond", Colour::Red))
        .with_labels(vec![AxisLabel::new(1, "now")])
        .with_axis(ValueAxis::new(None, Some(10.0), ""));
    let drawing = draw(&crowded, AREA);
    let said = texts(&drawing);
    assert!(
        said.contains(&"9.9".to_owned())
            && !said.contains(&"10".to_owned())
            && !said.contains(&"20".to_owned()),
        "{said:?}"
    );
    let red = ink(Colour::Red, 1.0);
    let dashes = strokes(&drawing)
        .into_iter()
        .filter(|(_, _, width, color)| *width == REFERENCE_WIDTH && *color == red)
        .count();
    assert!(dashes > 10 && dashes <= REFERENCE_DASHES + 1);
}

#[test]
fn a_chart_without_values_says_so_and_never_draws_an_empty_plot_as_quiet() {
    assert!(
        texts(&draw(&fixtures::unmeasured(), AREA)).contains(&"No data: not measured".to_owned())
    );
    assert!(texts(&draw(&Chart::new(2), AREA)).contains(&"No data".to_owned()));
    assert!(
        !texts(&draw(&fixtures::stale(), AREA))
            .iter()
            .any(|text| text.starts_with("No data"))
    );
}

#[test]
fn a_legend_shows_whole_items_as_they_fit_and_says_what_is_missing() {
    let plain = |rows: Vec<Vec<Cell>>| {
        rows.iter()
            .map(|row| crate::ui_text::plain(row))
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert_eq!(
        plain(legend(&fixtures::pressure(), 34)),
        "── mean 0.79  ── greatest 1.3"
    );
    assert_eq!(
        plain(legend(&fixtures::pressure(), 60)),
        "── mean 0.79  ── greatest 1.3  target 1"
    );
    assert_eq!(
        plain(legend(&fixtures::stale(), 60)),
        "── mean --  ── greatest no data  target 1"
    );
    assert_eq!(plain(legend(&fixtures::pressure(), 6)), "── me…\n── gr…");
    // A fixed window still filling, or a series that stopped within it, shows its newest value, not `--`; a live
    // chart's series without a value at its last point still shows `--`.
    let mut filling = fixtures::stale().with_time(tomori_protocol::chart::TimeAxis::Fixed {
        from_ms: 0,
        to_ms: 3_600_000,
    });
    filling.series[1].values = vec![Some(1.25), None];
    filling.points = 2;
    filling.series[0].values = vec![Some(0.5), None];
    assert_eq!(
        plain(legend(&filling, 60)),
        "── mean 0.50  ── greatest 1.2  target 1"
    );
    // A window ending before it begins is no time it can read, so it reads as one saying none, by its last point.
    let backwards = filling
        .clone()
        .with_time(tomori_protocol::chart::TimeAxis::Fixed {
            from_ms: 3_600_000,
            to_ms: 0,
        });
    assert_eq!(bounded(&backwards).time, None);
    assert_eq!(
        plain(legend(&backwards, 60)),
        "── mean --  ── greatest --  target 1"
    );
    let live = filling.with_time(tomori_protocol::chart::TimeAxis::Live { step_ms: 5_000 });
    assert_eq!(
        plain(legend(&live, 60)),
        "── mean --  ── greatest --  target 1"
    );
    assert!(legend(&Chart::new(2), 10).is_empty());
}

/// A series swinging between 0.9 and 1.3 at every point about a target of 1.0, shaded only above it, of `points`
/// points, with `others` more shades beside it.
fn swinging(points: u32, others: usize) -> Chart {
    let mut chart = Chart::new(points)
        .with_axis(ValueAxis::new(Some(0.0), Some(2.0), ""))
        .with_series(line(
            (0..points)
                .map(|index| Some(if index % 2 == 0 { 0.9 } else { 1.3 }))
                .collect(),
        ))
        .with_reference(Reference::new(1.0, "target", Colour::White))
        .with_shade(Shade::new(
            Edge::Reference { index: 0 },
            Edge::Series { index: 0 },
            true,
            Colour::Red,
        ));
    for _ in 0..others {
        chart = chart.with_shade(Shade::new(
            Edge::Reference { index: 0 },
            Edge::Series { index: 0 },
            false,
            Colour::Grey,
        ));
    }
    chart
}

#[test]
fn sharp_turns_are_rounded_with_a_dot_and_right_angles_overlap() {
    let zigzag = Chart::new(9)
        .with_axis(ValueAxis::new(Some(0.0), Some(1.0), ""))
        .with_series(line((0..9).map(|index| Some((index % 2) as f32)).collect()));
    let drawing = draw(&zigzag, AREA);
    assert_eq!(dots(&drawing).len(), 7);
    // At most so many.
    let many = Chart::new(CHART_POINTS)
        .with_axis(ValueAxis::new(Some(0.0), Some(1.0), ""))
        .with_series(line(
            (0..CHART_POINTS)
                .map(|index| Some((index % 2) as f32))
                .collect(),
        ));
    assert!(dots(&draw(&many, AREA)).len() <= JOINTS);
    // Steps turn by right angles: overlapped, no dots.
    assert!(dots(&draw(&fixtures::provisioning(), AREA)).is_empty());
}

/// The area `drawing` shades in `color`, in square font pixels.
fn shaded(drawing: &Drawing, color: Rgba) -> f32 {
    quads(drawing)
        .into_iter()
        .filter(|(_, filled)| *filled == color)
        .map(|(corners, _)| {
            // Its corners in order around it, top left, top right, bottom right and bottom left.
            let [a, b, d, c] = corners;
            let around = [a, b, c, d];
            (0..4)
                .map(|index| {
                    let ([x0, y0], [x1, y1]) = (around[index], around[(index + 1) % 4]);
                    x0 * y1 - x1 * y0
                })
                .sum::<f32>()
                .abs()
                / 2.0
        })
        .sum()
}

/// The area between `from` and `to`, or only where `to` is above `from`, as a plot of `drawing`'s size from `low` to
/// `high` shows it, worked out here apart from the drawing: both lines straight from point to point, clipped to the
/// range, summed over many thin strips.
fn exact(
    drawing: &Drawing,
    from: &[Option<f32>],
    to: &[Option<f32>],
    above: bool,
    (low, high): (f32, f32),
) -> f32 {
    let (top, bottom, left, right) = plot(drawing);
    let last = (from.len() - 1) as f32;
    let strips = 20_000;
    let width = (right - left) / strips as f32;
    let at = |values: &[Option<f32>], u: f32| {
        let index = (u as usize).min(values.len() - 1);
        let next = (index + 1).min(values.len() - 1);
        let (a, b) = (values[index]?, values[next]?);
        Some((a + (b - a) * (u - index as f32)).clamp(low, high))
    };
    (0..strips)
        .filter_map(|strip| {
            let u = (strip as f32 + 0.5) / strips as f32 * last;
            let (f, g) = (at(from, u)?, at(to, u)?);
            let gap = if above {
                (g - f).max(0.0)
            } else {
                (g - f).abs()
            };
            Some(gap / (high - low) * (bottom - top) * width)
        })
        .sum()
}

/// Ready and desired replicas swinging together between 0.2 and 1.8 at every one of `points` points, desired 0.1 above
/// ready, the gap shaded, with `others` more shades of it beside.
fn swinging_gap(points: u32, others: usize) -> (Chart, Vec<Option<f32>>, Vec<Option<f32>>) {
    let ready: Vec<Option<f32>> = (0..points)
        .map(|index| Some(if index % 2 == 0 { 0.2 } else { 1.8 }))
        .collect();
    let desired: Vec<Option<f32>> = ready
        .iter()
        .map(|value| value.map(|value| value + 0.1))
        .collect();
    let mut chart = Chart::new(points)
        .with_axis(ValueAxis::new(Some(0.0), Some(2.0), ""))
        .with_series(line(ready.clone()))
        .with_series(Series::new(
            "desired",
            Colour::Blue,
            SeriesStyle::Line,
            desired.clone(),
        ));
    for index in 0..=others {
        let colour = if index == 0 {
            Colour::Amber
        } else {
            Colour::Grey
        };
        chart = chart.with_shade(Shade::new(
            Edge::Series { index: 0 },
            Edge::Series { index: 1 },
            true,
            colour,
        ));
    }
    (chart, ready, desired)
}

#[test]
fn a_shaded_band_is_the_band_however_many_points_or_shades_and_never_lost() {
    for points in [61, 97, 101, 181, 256] {
        for others in [0, 1, 3] {
            let (chart, ready, desired) = swinging_gap(points, others);
            let drawing = draw(&chart, AREA);
            let amber = ink(Colour::Amber, SHADE_ALPHA);
            let count = quads(&drawing)
                .into_iter()
                .filter(|(_, color)| *color == amber)
                .count();
            assert!(
                count > 0 && count <= FILL_QUADS / (1 + others),
                "{points} {others}: {count}"
            );
            let (area, truth) = (
                shaded(&drawing, amber),
                exact(&drawing, &ready, &desired, true, (0.0, 2.0)),
            );
            assert!(
                (area - truth).abs() <= 0.05 * truth,
                "{points} {others}: {area} of {truth}"
            );
            // Only above a target, the swinging pressure too, never lost.
            let pressure = swinging(points, others);
            let drawing = draw(&pressure, AREA);
            let red = ink(Colour::Red, SHADE_ALPHA);
            let target = vec![Some(1.0); points as usize];
            let (area, truth) = (
                shaded(&drawing, red),
                exact(
                    &drawing,
                    &target,
                    &pressure.series[0].values,
                    true,
                    (0.0, 2.0),
                ),
            );
            assert!(
                area > 0.0 && (area - truth).abs() <= 0.05 * truth,
                "{points} {others}: {area} of {truth}"
            );
            // Never below the target.
            let (top, bottom, ..) = plot(&drawing);
            let line = bottom - (bottom - top) / 2.0;
            assert!(
                quads(&drawing)
                    .iter()
                    .filter(|(_, color)| *color == red)
                    .all(|(corners, _)| corners.iter().all(|[_, y]| *y <= line + 1e-3))
            );
        }
    }
    // The console's swinging pressure alike, above its target, shaded twice in the one colour.
    let chart = fixtures::swinging();
    let drawing = draw(&chart, AREA);
    let target = vec![Some(1.0); chart.points as usize];
    let truth = 2.0 * exact(&drawing, &target, &chart.series[0].values, true, (0.0, 2.0));
    let area = shaded(&drawing, ink(Colour::Red, SHADE_ALPHA));
    assert!((area - truth).abs() <= 0.05 * truth, "{area} of {truth}");
    // The console's tracking chart alike, both its shades the narrow band.
    let chart = fixtures::tracking();
    let drawing = draw(&chart, AREA);
    let truth = exact(
        &drawing,
        &chart.series[0].values,
        &chart.series[1].values,
        true,
        (0.0, 2.0),
    );
    for colour in [Colour::Amber, Colour::Red] {
        let area = shaded(&drawing, ink(colour, SHADE_ALPHA));
        assert!((area - truth).abs() <= 0.05 * truth, "{area} of {truth}");
    }
}

#[test]
fn a_live_chart_s_shading_changes_little_as_it_gains_a_point() {
    // A point more, about where an exact shading would once have given way to columns, moves the shaded area a little.
    for (points, others) in [(96, 0), (97, 0), (100, 1), (101, 1), (180, 1), (181, 3)] {
        let (before, ..) = swinging_gap(points, others);
        let (after, ..) = swinging_gap(points + 1, others);
        let amber = ink(Colour::Amber, SHADE_ALPHA);
        let (a, b) = (
            shaded(&draw(&before, AREA), amber),
            shaded(&draw(&after, AREA), amber),
        );
        assert!((a - b).abs() < 0.1 * a, "{points} {others}: {a} then {b}");
    }
}

#[test]
fn shading_is_clipped_to_the_plot_and_shows_nothing_where_the_edges_have_no_gap() {
    // Two lines that cross, between them, everywhere but where they meet; only above, half.
    let crossing = |above: bool, max: f32| {
        Chart::new(2)
            .with_axis(ValueAxis::new(Some(0.0), Some(max), ""))
            .with_series(line(vec![Some(0.0), Some(4.0)]))
            .with_series(line(vec![Some(4.0), Some(0.0)]))
            .with_shade(Shade::new(
                Edge::Series { index: 0 },
                Edge::Series { index: 1 },
                above,
                Colour::Green,
            ))
    };
    let green = ink(Colour::Green, SHADE_ALPHA);
    let both = draw(&crossing(false, 4.0), AREA);
    let half = draw(&crossing(true, 4.0), AREA);
    let (a, b) = (shaded(&both, green), shaded(&half, green));
    assert!((a / b - 2.0).abs() < 0.05, "{a} {b}");
    let truth = exact(
        &both,
        &[Some(0.0), Some(4.0)],
        &[Some(4.0), Some(0.0)],
        false,
        (0.0, 4.0),
    );
    assert!((a - truth).abs() < 0.02 * truth);
    // Clipped to a lower fixed end, held within the plot, and the area so clipped.
    let clipped = draw(&crossing(false, 3.0), AREA);
    let (top, ..) = plot(&clipped);
    assert!(
        quads(&clipped)
            .iter()
            .all(|(corners, _)| corners.iter().all(|[_, y]| *y >= top - 1e-3))
    );
    let truth = exact(
        &clipped,
        &[Some(0.0), Some(4.0)],
        &[Some(4.0), Some(0.0)],
        false,
        (0.0, 3.0),
    );
    assert!((shaded(&clipped, green) - truth).abs() < 0.02 * truth);
    // Wholly beyond the plot, or with no gap at all, nothing.
    let beyond = Chart::new(2)
        .with_axis(ValueAxis::new(Some(0.0), Some(1.0), ""))
        .with_series(line(vec![Some(2.0), Some(3.0)]))
        .with_reference(Reference::new(5.0, "", Colour::White))
        .with_shade(Shade::new(
            Edge::Series { index: 0 },
            Edge::Reference { index: 0 },
            false,
            Colour::Green,
        ));
    assert!(quads(&draw(&beyond, AREA)).is_empty());
    // An edge that names nothing, or a break, nothing there.
    let mut named = Chart::new(3)
        .with_series(line(vec![Some(1.0), Some(2.0), Some(3.0)]).with_breaks(vec![0]))
        .with_reference(Reference::new(0.5, "", Colour::White))
        .with_shade(Shade::new(
            Edge::Reference { index: 0 },
            Edge::Series { index: 0 },
            false,
            Colour::Green,
        ));
    let drawing = draw(&named, AREA);
    let (.., left, right) = plot(&drawing);
    let middle = (left + right) / 2.0;
    assert!(
        quads(&drawing)
            .iter()
            .all(|(corners, _)| corners[0][0] >= middle - 1e-3)
    );
    named.shades[0].to = Edge::Unknown;
    assert!(quads(&draw(&named, AREA)).is_empty());
    named.shades[0].from = Edge::Series { index: 7 };
    named.shades[0].to = Edge::Reference { index: 0 };
    assert!(quads(&draw(&named, AREA)).is_empty());
    // A gap leaves its stretch unshaded, never shaded as zero.
    let gappy = Chart::new(3)
        .with_series(line(vec![Some(1.0), None, Some(3.0)]))
        .with_reference(Reference::new(0.5, "", Colour::White))
        .with_shade(Shade::new(
            Edge::Reference { index: 0 },
            Edge::Series { index: 0 },
            false,
            Colour::Green,
        ));
    assert!(quads(&draw(&gappy, AREA)).is_empty());
}

#[test]
fn an_area_is_shaded_to_zero_on_either_side_of_it() {
    let chart = Chart::new(2).with_series(Series::new(
        "a",
        Colour::Blue,
        SeriesStyle::Area,
        vec![Some(-2.0), Some(2.0)],
    ));
    let drawing = draw(&chart, AREA);
    let blue = ink(Colour::Blue, AREA_ALPHA);
    let truth = exact(
        &drawing,
        &[Some(0.0), Some(0.0)],
        &[Some(-2.0), Some(2.0)],
        false,
        (-2.0, 2.0),
    );
    assert!((shaded(&drawing, blue) - truth).abs() < 0.02 * truth);
    // Each column stands where the area is: those on the left below zero, those on the right above it.
    let (top, bottom, left, right) = plot(&drawing);
    let zero = (top + bottom) / 2.0;
    for (corners, _) in quads(&drawing) {
        let middle = (corners[0][0] + corners[1][0]) / 2.0;
        if middle < (left + right) / 2.0 - 2.0 {
            assert!(corners[0][1] >= zero - 1e-3, "{corners:?}");
        } else if middle > (left + right) / 2.0 + 2.0 {
            assert!(corners[2][1] <= zero + 1e-3, "{corners:?}");
        }
    }
}

#[test]
fn a_step_series_of_many_changes_keeps_its_square_corners_line_and_shading_alike() {
    let levels: Vec<Option<f32>> = (0..CHART_POINTS)
        .map(|index| Some(((index * 7919) % 10) as f32))
        .collect();
    let chart = Chart::new(CHART_POINTS)
        .with_axis(ValueAxis::new(Some(0.0), Some(10.0), ""))
        .with_series(Series::new(
            "steps",
            Colour::Blue,
            SeriesStyle::Step,
            levels,
        ))
        .with_reference(Reference::new(5.0, "", Colour::White))
        .with_shade(Shade::new(
            Edge::Reference { index: 0 },
            Edge::Series { index: 0 },
            true,
            Colour::Amber,
        ))
        .with_shade(Shade::new(
            Edge::Reference { index: 0 },
            Edge::Series { index: 0 },
            false,
            Colour::Grey,
        ));
    let drawing = draw(&chart, AREA);
    let blue = ink(Colour::Blue, 1.0);
    let lines: Vec<_> = strokes(&drawing)
        .into_iter()
        .filter(|(.., color)| *color == blue)
        .collect();
    assert!(lines.len() <= LINE_VERTICES, "{}", lines.len());
    assert!(
        lines
            .iter()
            .all(|(from, to, ..)| (from[0] - to[0]).abs() < 1e-3 || (from[1] - to[1]).abs() < 1e-3)
    );
    // Its shading in upright, level columns.
    let amber = ink(Colour::Amber, SHADE_ALPHA);
    let shades: Vec<_> = quads(&drawing)
        .into_iter()
        .filter(|(_, color)| *color == amber)
        .collect();
    assert!(!shades.is_empty());
    assert!(
        shades
            .iter()
            .all(|(corners, _)| corners[0][1] == corners[1][1] && corners[0][0] == corners[2][0])
    );
    assert_eq!(super::columns(&[[1.0, 2.0]], 8), [[1.0, 2.0]]);
    // Thinned by columns of the plot: its ends, and each column's lowest and highest, once where there is one point.
    assert_eq!(
        gridded(
            &[
                [0.0, 0.0],
                [1.0, 5.0],
                [5.0, 1.0],
                [6.0, 9.0],
                [7.0, 4.0],
                [11.0, 3.0]
            ],
            0.0,
            4.0
        ),
        [[0.0, 0.0], [1.0, 5.0], [5.0, 1.0], [6.0, 9.0], [11.0, 3.0]]
    );
    // The console's many steps alike.
    let drawing = draw(&fixtures::stepping(), AREA);
    let green = ink(Colour::Green, 1.0);
    let lines: Vec<_> = strokes(&drawing)
        .into_iter()
        .filter(|(.., color)| *color == green)
        .collect();
    assert!(!lines.is_empty() && lines.len() <= LINE_VERTICES);
    assert!(
        lines
            .iter()
            .all(|(from, to, ..)| (from[0] - to[0]).abs() < 1e-3 || (from[1] - to[1]).abs() < 1e-3)
    );
}

#[test]
fn a_dashed_line_is_always_dashed_its_dashes_bounded_and_its_legend_says_so() {
    // Four series swinging across the plot at every one of 256 points, and a noisy one, each dashed all along: every
    // dash of the plot's pattern drawn, nothing in its gaps, and no more dashes than the plot has periods.
    let colours = [Colour::Teal, Colour::Amber, Colour::Blue, Colour::Green];
    let zigzag = |points: u32| {
        let mut chart = Chart::new(points).with_axis(ValueAxis::new(Some(0.0), Some(1.0), ""));
        for (index, colour) in colours.into_iter().enumerate() {
            let values = (0..points)
                .map(|point| Some(((point as usize + index) % 2) as f32))
                .collect();
            let series = Series::new("a", colour, SeriesStyle::Line, values).with_dashed(true);
            chart = chart.with_series(series.with_width(4.0));
        }
        chart
    };
    let noisy = |spread: f32| {
        let values = (0..CHART_POINTS as usize)
            .map(|point| Some(1.0 + spread * (((point * 7919) % 101) as f32 / 50.0 - 1.0)))
            .collect();
        Chart::new(CHART_POINTS)
            .with_axis(ValueAxis::new(Some(0.0), Some(2.0), ""))
            .with_series(
                Series::new("a", Colour::Teal, SeriesStyle::Line, values).with_dashed(true),
            )
    };
    for area in [AREA, WIDE] {
        for (chart, colours) in [
            (zigzag(CHART_POINTS), &colours[..]),
            (noisy(0.4), &colours[..1]),
            (noisy(0.8), &colours[..1]),
        ] {
            let drawing = draw(&chart, area);
            let (.., left, right) = plot(&drawing);
            let period = dash_period(right - left, LINE_VERTICES);
            let on = period * DASH.0 / (DASH.0 + DASH.1);
            let periods = ((right - left) / period).ceil() as usize;
            for colour in colours {
                let dashes: Vec<_> = strokes(&drawing)
                    .into_iter()
                    .filter(|(.., color)| *color == ink(*colour, 1.0))
                    .collect();
                assert!(dashes.len() <= 2 * LINE_VERTICES, "{}", dashes.len());
                let within = |x: f32| ((x - left) % period) <= on + 1e-3;
                assert!(
                    dashes
                        .iter()
                        .all(|(from, to, ..)| within(from[0]) && within(to[0]))
                );
                for index in 0..periods {
                    let start = left + index as f32 * period;
                    let end = (start + on).min(right);
                    let drawn = dashes.iter().any(|(from, to, ..)| {
                        from[0].min(to[0]) < end - 1e-3 && from[0].max(to[0]) > start + 1e-3
                    });
                    assert!(drawn, "{} {index} of {periods}", area.width);
                }
            }
        }
    }
    // A point added at its end changes only its end: the dashes before it are the same.
    let measured = |count: usize| {
        let values = (0..CHART_POINTS as usize)
            .map(|index| (index < count).then(|| (index as f32 / 7.0).sin()))
            .collect();
        Chart::new(CHART_POINTS)
            .with_axis(ValueAxis::new(Some(-1.0), Some(1.0), ""))
            .with_series(line(values).with_dashed(true))
    };
    let teal = ink(Colour::Teal, 1.0);
    let before = |count: usize| {
        let drawing = draw(&measured(count), AREA);
        let (.., left, right) = plot(&drawing);
        let edge = left + (right - left) * (count - 2) as f32 / (CHART_POINTS - 1) as f32;
        strokes(&drawing)
            .into_iter()
            .filter(|(from, to, _, color)| *color == teal && from[0] < edge && to[0] < edge)
            .collect::<Vec<_>>()
    };
    for count in [60, 100, 140] {
        let (one, two) = (before(count), before(count + 1));
        assert!(one.len() > 5);
        assert_eq!(one[..one.len() - 1], two[..one.len() - 1], "{count}");
    }
    // A short dashed line keeps its dashes, a short gap apart across the plot.
    let drawing = draw(&fixtures::sampler(), AREA);
    let amber = ink(Colour::Amber, 1.0);
    let dashed: Vec<_> = strokes(&drawing)
        .into_iter()
        .filter(|(.., color)| *color == amber)
        .collect();
    for pair in dashed.windows(2) {
        let (end, start) = (pair[0].1, pair[1].0);
        assert!((start[0] - end[0]).abs() <= DASH.1 + 1e-3);
    }
    // A flat dashed line across the widest plot is dashed, its dashes as the plot's size makes them.
    let flat = Chart::new(2).with_series(line(vec![Some(1.0), Some(1.0)]).with_dashed(true));
    let drawing = draw(&flat, WIDE);
    let (.., left, right) = plot(&drawing);
    let dashes: Vec<_> = strokes(&drawing)
        .into_iter()
        .filter(|(.., color)| *color == teal)
        .collect();
    let expected = ((right - left) / dash_period(right - left, LINE_VERTICES)).ceil() as usize;
    assert_eq!(dashes.len(), expected);
    assert!(expected > 50 && expected <= LINE_VERTICES / 2 + 1);
    // Its key in the legend is two dashes, a solid series' a line.
    let legend = crate::ui_text::plain(&legend(&zigzag(4), 34)[0]);
    assert!(legend.starts_with("─ ─ a"), "{legend}");
    assert!(
        crate::ui_text::plain(&super::legend(&fixtures::pressure(), 34)[0]).starts_with("── mean")
    );
}

/// Pressure at 0.8 but for a spike to 1.9 at one point in the middle of `points`, shaded above a 1.0 target, with
/// `others` more shades of it beside.
fn spike(points: u32, others: usize) -> (Chart, usize) {
    let middle = points as usize / 2;
    let values = (0..points as usize)
        .map(|index| Some(if index == middle { 1.9 } else { 0.8 }))
        .collect();
    let mut chart = Chart::new(points)
        .with_axis(ValueAxis::new(Some(0.0), Some(2.0), ""))
        .with_series(line(values))
        .with_reference(Reference::new(1.0, "", Colour::White));
    for index in 0..=others {
        let colour = if index == 0 {
            Colour::Red
        } else {
            Colour::Grey
        };
        chart = chart.with_shade(Shade::new(
            Edge::Reference { index: 0 },
            Edge::Series { index: 0 },
            true,
            colour,
        ));
    }
    (chart, middle)
}

/// A 4:1 slot's plot, as wide as one of a wall five times a standard slot's size.
const WIDE: Area = Area {
    x: 0.0,
    y: 36.0,
    width: 1_300.0,
    height: 132.0,
};

/// How a spike is drawn: how far above the target its line and its shading reach, in font pixels; from where to where
/// across its shading is, and its line is above the target.
struct Reach {
    line: f32,
    shading: f32,
    across: (f32, f32),
    excursion: (f32, f32),
}

/// How the spike of `points` with `others` more shades is drawn in `area`.
fn spike_reach(points: u32, others: usize, area: Area) -> Reach {
    let (chart, middle) = spike(points, others);
    let drawing = draw(&chart, area);
    let (top, bottom, left, right) = plot(&drawing);
    let target = bottom - (bottom - top) / 2.0;
    let teal = ink(Colour::Teal, 1.0);
    let peak = strokes(&drawing)
        .into_iter()
        .filter(|(.., color)| *color == teal)
        .flat_map(|(from, to, ..)| [from[1], to[1]])
        .fold(f32::MAX, f32::min);
    let red = ink(Colour::Red, SHADE_ALPHA);
    let shaded: Vec<[f32; 2]> = quads(&drawing)
        .into_iter()
        .filter(|(_, color)| *color == red)
        .flat_map(|(corners, _)| corners)
        .collect();
    let highest = shaded.iter().map(|[_, y]| *y).fold(f32::MAX, f32::min);
    let across = shaded
        .iter()
        .map(|[x, _]| *x)
        .fold((f32::MAX, f32::MIN), |(low, high), x| {
            (low.min(x), high.max(x))
        });
    // The line is above the target from a fifth of the way from the point before the spike to a fifth of the way back.
    let step = (right - left) / (points - 1) as f32;
    let x = left + step * middle as f32;
    Reach {
        line: target - peak,
        shading: target - highest,
        across,
        excursion: (x - step * 0.9 / 1.1, x + step * 0.9 / 1.1),
    }
}

#[test]
fn a_spike_s_shading_reaches_its_line_s_peak_and_spreads_as_far_as_it_within_a_pixel() {
    for area in [AREA, WIDE] {
        for points in [61, 97, 101, 181, 256] {
            for others in [0, 3] {
                let reach = spike_reach(points, others, area);
                let case = format!("{} {points} {others}", area.width);
                assert!(
                    (reach.line - reach.shading).abs() <= 1.0,
                    "{case}: {} of {}",
                    reach.shading,
                    reach.line
                );
                let ((low, high), (from, to)) = (reach.across, reach.excursion);
                assert!(
                    (low - from).abs() <= 1.0 && (high - to).abs() <= 1.0,
                    "{case}: {low}..{high} of {from}..{to}"
                );
            }
        }
    }
}

/// The places across `drawing`'s plot, a tenth of a font pixel apart, at which `value` is at most `level`: where a
/// region shaded above `level` has no gap.
fn closed(drawing: &Drawing, values: &[Option<f32>], level: f32) -> Vec<f32> {
    let (.., left, right) = plot(drawing);
    let last = values.len() - 1;
    (0..((right - left) * 10.0) as usize)
        .map(|tenth| left + tenth as f32 / 10.0)
        .filter(|x| {
            let at = (x - left) / (right - left) * last as f32;
            let index = (at as usize).min(last - 1);
            let (a, b) = (values[index].unwrap(), values[index + 1].unwrap());
            a + (b - a) * (at - index as f32) <= level
        })
        .collect()
}

/// Whether any quad of `drawing` in `color` reaches across `x`.
fn covers(drawing: &Drawing, color: Rgba, x: f32) -> bool {
    quads(drawing)
        .into_iter()
        .filter(|(_, filled)| *filled == color)
        .any(|(corners, _)| {
            let (low, high) = corners
                .iter()
                .fold((f32::MAX, f32::MIN), |(low, high), [x, _]| {
                    (low.min(*x), high.max(*x))
                });
            x > low + 1e-3 && x < high - 1e-3
        })
}

#[test]
fn nothing_is_shaded_where_the_gap_closes_however_many_points_or_shades() {
    let red = ink(Colour::Red, SHADE_ALPHA);
    for area in [AREA, WIDE] {
        for points in [61, 97, 101, 181, 256] {
            for others in [0, 3] {
                let chart = swinging(points, others);
                let drawing = draw(&chart, area);
                let closed = closed(&drawing, &chart.series[0].values, 1.0);
                assert!(!closed.is_empty());
                assert!(
                    closed.iter().all(|x| !covers(&drawing, red, *x)),
                    "{} {points} {others}",
                    area.width
                );
            }
        }
    }
}

#[test]
fn two_spikes_with_a_dip_between_are_each_shaded_to_their_peak_and_the_dip_not_at_all() {
    // Two points apart, back below the target between, in a plot 1,500 font pixels wide with four shades.
    let wide = Area {
        width: 1_560.0,
        ..WIDE
    };
    let (mut chart, middle) = spike(181, 3);
    chart.series[0].values[middle + 2] = Some(1.9);
    let drawing = draw(&chart, wide);
    let (top, bottom, left, right) = plot(&drawing);
    let red = ink(Colour::Red, SHADE_ALPHA);
    let closed = closed(&drawing, &chart.series[0].values, 1.0);
    let step = (right - left) / 180.0;
    let dip = left + step * (middle + 1) as f32;
    assert!(closed.iter().any(|x| (x - dip).abs() < step * 0.1));
    assert!(closed.iter().all(|x| !covers(&drawing, red, *x)));
    // Each reaches its line's peak, 0.9 above the target, within a pixel.
    let peak = (bottom - top) * 0.9 / 2.0;
    let target = bottom - (bottom - top) / 2.0;
    for spike in [middle, middle + 2] {
        let x = left + step * spike as f32;
        let highest = quads(&drawing)
            .into_iter()
            .filter(|(_, color)| *color == red)
            .flat_map(|(corners, _)| corners)
            .filter(|[at, _]| (at - x).abs() < step)
            .map(|[_, y]| target - y)
            .fold(0.0_f32, f32::max);
        assert!(
            (highest - peak).abs() <= 1.0,
            "{spike}: {highest} of {peak}"
        );
    }
}

#[test]
fn the_palette_s_colours_are_legible_on_the_plot() {
    // Each of the series' colours, and white, the reference lines', at least 4.5 times as bright as the plot over the
    // face, as text must be to be legible. How far apart they are is `tomori-protocol`'s to check.
    let luminance = |[r, g, b]: [f32; 3]| 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let face = [0.02, 0.035, 0.06];
    let plot =
        std::array::from_fn(|channel| PLOT[channel] * PLOT[3] + face[channel] * (1.0 - PLOT[3]));
    for (name, colour) in Colour::NAMED {
        let contrast = (luminance(colour.rgb()) + 0.05) / (luminance(plot) + 0.05);
        assert!(contrast >= 4.5, "{name}: {contrast}");
    }
}

#[test]
fn every_series_of_eight_is_told_apart_by_its_colour_alone() {
    // Each series in its own colour of the palette, with no marks: no rings, squares or dots but where a line leaves
    // the plot or rounds a joint, as lines and as bars.
    let unmarked = |drawing: &Drawing| {
        drawing.shapes.iter().all(|shape| {
            !matches!(
                shape,
                Shape::Ring { .. }
                    | Shape::Rect {
                        outline: Some(_),
                        ..
                    }
            )
        }) && dots(drawing).iter().all(|(_, radius, _)| *radius < 3.0)
    };
    let lines = fixtures::regions();
    let colours: Vec<_> = lines.series.iter().map(|series| series.colour).collect();
    assert_eq!(colours, Colour::SERIES);
    assert!(unmarked(&draw(&lines, AREA)));
    // Bars: each series' bars in its own colour, and nothing else drawn in it.
    let bars = fixtures::bars(CHART_SERIES);
    let colours: Vec<_> = bars.series.iter().map(|series| series.colour).collect();
    assert_eq!(colours, Colour::SERIES);
    for area in [AREA, WIDE] {
        let drawing = draw(&bars, area);
        assert!(unmarked(&drawing));
        assert!(dots(&drawing).is_empty());
        for series in &bars.series {
            assert!(
                !fills(&drawing, ink(series.colour, 1.0)).is_empty(),
                "{}",
                series.name
            );
        }
    }
}

#[test]
fn eight_series_are_drawn_in_as_many_pieces_as_four_their_lines_thinned_to_a_share() {
    assert_eq!(share(LINE_VERTICES, 1), LINE_VERTICES);
    assert_eq!(share(LINE_VERTICES, UNSHARED), LINE_VERTICES);
    assert_eq!(share(LINE_VERTICES, CHART_SERIES), LINE_VERTICES / 2);
    // Eight series zigzagging at every one of 256 points: each thinned to its share, keeping every swing's extremes.
    let mut chart = Chart::new(CHART_POINTS).with_axis(ValueAxis::new(Some(0.0), Some(1.0), ""));
    for (index, colour) in Colour::SERIES.into_iter().enumerate() {
        chart = chart.with_series(Series::new(
            "a",
            colour,
            SeriesStyle::Line,
            (0..CHART_POINTS)
                .map(|point| Some(((point as usize + index) % 2) as f32))
                .collect(),
        ));
    }
    let drawing = draw(&chart, AREA);
    let (top, bottom, ..) = plot(&drawing);
    let area = drawing.plot.clone().unwrap();
    assert_eq!(area.thinned.len(), CHART_SERIES);
    for (index, runs) in &area.thinned {
        assert!(runs.iter().map(Vec::len).sum::<usize>() <= share(LINE_VERTICES, CHART_SERIES) + 2);
        let ys: Vec<f32> = runs.iter().flatten().map(|point| point[1]).collect();
        assert!(ys.iter().any(|y| (y - top).abs() < 1.0), "{index}");
        assert!(ys.iter().any(|y| (y - bottom).abs() < 1.0), "{index}");
    }
    let four = {
        let mut four = chart.clone();
        four.series.truncate(UNSHARED);
        pieces(&draw(&four, AREA))
    };
    assert!(
        pieces(&drawing) <= four + 16,
        "{} of {four}",
        pieces(&drawing)
    );
}

#[test]
fn several_series_of_bars_stand_side_by_side_each_at_least_two_font_pixels_wide() {
    // One alone keeps a bar for each stretch of 128.
    let one = fixtures::bars(1);
    let drawing = draw(&one, AREA);
    assert_eq!(
        fills(&drawing, ink(one.series[0].colour, 1.0)).len(),
        LINE_VERTICES
    );
    assert_eq!(drawing.plot.unwrap().stretches, LINE_VERTICES);
    for count in [2, 4, 8] {
        for area in [AREA, WIDE] {
            let chart = fixtures::bars(count);
            let drawing = draw(&chart, area);
            let (_, _, left, right) = plot(&drawing);
            let plotted = drawing.plot.clone().unwrap();
            let stretches = plotted.stretches;
            assert_eq!(stretches, bar_stretches(&chart, right - left));
            // Thinned only where a stretch for each point would make them narrower: eight in a slot are a few dozen.
            assert!(
                (4..=LINE_VERTICES).contains(&stretches),
                "{count}: {stretches}"
            );
            if count == 8 && area == AREA {
                assert!(stretches < 32, "{stretches}");
            }
            // Each series a bar in each stretch, each at least two font pixels wide, within the plot, in its place.
            let mut all = Vec::new();
            for (place, series) in chart.series.iter().enumerate() {
                let drawn = fills(&drawing, ink(series.colour, 1.0));
                assert_eq!(drawn.len(), stretches, "{count}: {place}");
                for (x, _, width, _) in &drawn {
                    assert!(*width >= BAR_WIDTH - 0.05, "{count}: {width}");
                    assert!(*x >= left - 1e-3 && x + width <= right + 1e-3);
                }
                all.extend(drawn.into_iter().map(|(x, _, width, _)| (x, width, place)));
            }
            // None overlapping another, and in each stretch the series in their order, left to right.
            all.sort_by(|a, b| a.0.total_cmp(&b.0));
            for pair in all.windows(2) {
                assert!(
                    pair[0].0 + pair[0].1 <= pair[1].0 + 1e-3,
                    "{count}: {pair:?}"
                );
            }
            for group in all.chunks(count) {
                assert!(
                    group.iter().map(|bar| bar.2).eq(0..count),
                    "{count}: {group:?}"
                );
            }
            // The readout reads each the bar drawn: of the groups drawn, the one that stands about the place pointed
            // at, its middle the nearest, and in it each series' bar, a dot at its top, where the bar is drawn to.
            let readout = super::readout::Readout::new(&chart, &plotted, 100.0, (2000.0, 400.0));
            let pointed = plotted.x(100.0);
            let middles: Vec<f32> = all
                .chunks(count)
                .map(|group| (group[0].0 + group[count - 1].0 + group[count - 1].1) / 2.0)
                .collect();
            let about = (0..stretches)
                .min_by(|a, b| {
                    (middles[*a] - pointed)
                        .abs()
                        .total_cmp(&(middles[*b] - pointed).abs())
                })
                .unwrap();
            for (index, series) in chart.series.iter().enumerate() {
                let mut drawn = fills(&drawing, ink(series.colour, 1.0));
                drawn.sort_by(|a, b| a.0.total_cmp(&b.0));
                let (x, top, width, _) = drawn[about];
                // Its group stands about the place pointed at, within its own width of it, and this bar is of it.
                let wide = width * count as f32;
                assert!((middles[about] - pointed).abs() < wide, "{pointed}");
                assert!((x + width / 2.0 - middles[about]).abs() < wide / 2.0);
                let read = bar_at(&chart, index, 100.0, stretches).unwrap();
                assert!((plotted.y(read) - top).abs() < 0.05, "{read}: {top}");
                assert_eq!(readout.dots[index].0, [pointed, plotted.y(read)]);
            }
        }
    }
    // Too narrow a plot for two-pixel bars even in one stretch draws them in one, as narrow as they must be.
    assert_eq!(bar_stretches(&fixtures::bars(8), 4.0), 1);
    assert_eq!(bar_stretches(&Chart::new(256), 300.0), LINE_VERTICES);
    let mut few = fixtures::bars(3);
    few.points = 6;
    assert_eq!(bar_stretches(&few, 300.0), 6);
    // A readout of nothing reads nothing; nonsense reads the oldest.
    let chart = fixtures::bars(2);
    assert_eq!(bar_at(&chart, 5, 1.0, 10), None);
    assert_eq!(bar_at(&chart, 0, f32::NAN, 10), bar_at(&chart, 0, 0.0, 10));
    let mut gap = fixtures::bars(2);
    gap.series[1].values = vec![None; 256];
    assert_eq!(bar_at(&gap, 1, 3.0, 10), None);
}

/// The requests in each of four buckets of 15 minutes, the third missing, as bars, labelled at their edges.
fn buckets() -> Chart {
    Chart::new(4)
        .with_buckets(true)
        .with_labels(vec![
            AxisLabel::new(0, "-1 h"),
            AxisLabel::new(2, "-30 min"),
            AxisLabel::new(4, "now"),
        ])
        .with_series(Series::new(
            "requests",
            Colour::Teal,
            SeriesStyle::Bars,
            vec![Some(2.0), Some(4.0), None, Some(8.0)],
        ))
}

#[test]
fn a_chart_of_buckets_draws_each_bar_across_its_bucket_from_the_window_s_start_to_its_end() {
    let chart = buckets();
    let drawing = draw(&chart, AREA);
    let (_, _, left, right) = plot(&drawing);
    // The plot is as many buckets wide as the chart has, with no slot beside them.
    let pitch = (right - left) / 4.0;
    let plotted = drawing.plot.clone().unwrap();
    assert_eq!(plotted.steps, 4);
    // Each bar stands in the middle of its own bucket, whole, the first clear of the plot's left edge and the last of
    // its right, a missing one not drawn.
    let bars = fills(&drawing, ink(Colour::Teal, 1.0));
    assert_eq!(bars.len(), 3);
    for ((x, _, width, _), bucket) in bars.iter().zip([0.0, 1.0, 3.0]) {
        assert!((width - pitch * BAR).abs() < 1e-3, "{width}");
        let middle = left + pitch * (bucket + 0.5);
        assert!((x + width / 2.0 - middle).abs() < 1e-3, "{bucket}: {x}");
        assert!(*x >= left + pitch * bucket && x + width <= left + pitch * (bucket + 1.0));
    }
    // The same bars as instants stand on their points, the first and last half cut away at the plot's edges, the
    // plot one fewer steps wide than it has bars.
    let instants = draw(&chart.clone().with_buckets(false), AREA);
    let stood = fills(&instants, ink(Colour::Teal, 1.0));
    let apart = (right - left) / 3.0;
    assert_eq!(instants.plot.as_ref().unwrap().steps, 3);
    assert!((stood[0].0 - left).abs() < 1e-3 && (stood[0].2 - apart * BAR / 2.0).abs() < 1e-3);
    assert!((stood[2].0 + stood[2].2 - right).abs() < 1e-3);
    // Its labels stand at its buckets' edges: where its first begins, between its second and third, and where its
    // last ends, a grid line down at each.
    let label = |text: &str| {
        let label = drawing
            .labels
            .iter()
            .find(|label| crate::ui_text::plain(&label.cells) == text);
        let label = label.unwrap();
        (label.x, label.x + label.width())
    };
    assert!((label("-1 h").0 - left).abs() < 1e-3);
    let middle = label("-30 min");
    assert!(((middle.0 + middle.1) / 2.0 - (left + right) / 2.0).abs() < 1e-3);
    assert!((label("now").1 - right).abs() < 3.0);
    let (top, bottom, ..) = plot(&drawing);
    for x in [left, (left + right) / 2.0, right] {
        assert!(
            strokes(&drawing).iter().any(|(from, to, ..)| {
                (from[0] - x).abs() < 1e-3 && *from == [from[0], top] && *to == [from[0], bottom]
            }),
            "{x}"
        );
    }
    // A label where its last bucket ends is kept, though a chart of instants has no point there, and none beyond.
    let ends = |chart: &Chart| -> Vec<u32> {
        let mut chart = chart.clone();
        chart.labels.push(AxisLabel::new(5, "beyond"));
        bounded(&chart)
            .labels
            .iter()
            .map(|label| label.at)
            .collect()
    };
    assert_eq!(ends(&chart), [0, 2, 4]);
    assert_eq!(ends(&chart.clone().with_buckets(false)), [0, 2]);
    assert!(bounded(&chart).buckets);
    // A place on its plot is so many steps from where its first bucket begins, and its bar the bucket that holds it.
    let down = plotted.top + plotted.height / 2.0;
    assert_eq!(plotted.at([left, down]), Some(0.0));
    assert_eq!(plotted.at([right, down]), Some(4.0));
    assert_eq!(plotted.x(2.0), (left + right) / 2.0);
    for (at, value) in [
        (0.0, Some(2.0)),
        (0.9, Some(2.0)),
        (1.0, Some(4.0)),
        (1.9, Some(4.0)),
        (2.5, None),
        (3.1, Some(8.0)),
        (4.0, Some(8.0)),
        (f32::NAN, Some(2.0)),
    ] {
        assert_eq!(bar_at(&chart, 0, at, plotted.stretches), value, "{at}");
    }
    // Its readout stands where it is pointed at, in the older half of the last bucket, and reads that bucket, a dot
    // at its bar's top.
    let readout = super::readout::Readout::new(&chart, &plotted, 3.1, (306.0, 180.0));
    assert_eq!(readout.x, plotted.x(3.1));
    assert_eq!(readout.lines[0].0, "-14 min");
    assert_eq!(readout.lines[1].0, "requests 8");
    assert_eq!(
        readout.dots,
        [([readout.x, plotted.y(8.0)], ink(Colour::Teal, 1.0))]
    );
}

#[test]
fn a_day_of_buckets_fills_its_plot_with_a_bar_for_each_and_every_label() {
    let chart = fixtures::requests();
    let drawing = draw(&chart, AREA);
    let (_, _, left, right) = plot(&drawing);
    // 96 bars, each as wide, none cut, evenly from the plot's left edge to its right, a gap as wide before the first as
    // after the last: no slot is left empty at the window's start.
    let bars = fills(&drawing, ink(Colour::Teal, 1.0));
    assert_eq!(bars.len(), 96);
    let pitch = (right - left) / 96.0;
    assert!(
        bars.iter()
            .all(|(_, _, width, _)| (width - pitch * BAR).abs() < 1e-3)
    );
    let (first, last) = (bars[0], bars[95]);
    let before = first.0 - left;
    let after = right - (last.0 + last.2);
    assert!((before - after).abs() < 1e-2, "{before} {after}");
    assert!(
        (before - pitch * (1.0 - BAR) / 2.0).abs() < 1e-2,
        "{before}"
    );
    // Its first and last labels, the window's start and now, stand at the plot's edges, and the middle one at its
    // middle.
    let said = texts(&drawing);
    for text in ["-24 h", "-12 h", "now"] {
        assert!(said.contains(&text.to_owned()), "{text}: {said:?}");
    }
}

#[test]
fn lines_and_shading_on_a_chart_of_buckets_run_between_the_middles_of_its_buckets() {
    // A line rising over four buckets, its area shaded, and a target it crosses, shaded above.
    let chart = Chart::new(4)
        .with_buckets(true)
        .with_axis(ValueAxis::new(Some(0.0), Some(10.0), ""))
        .with_series(Series::new(
            "p99",
            Colour::Amber,
            SeriesStyle::Area,
            vec![Some(2.0), Some(4.0), Some(6.0), Some(8.0)],
        ))
        .with_reference(Reference::new(5.0, "target", Colour::White))
        .with_shade(Shade::new(
            Edge::Reference { index: 0 },
            Edge::Series { index: 0 },
            true,
            Colour::Red,
        ));
    let drawing = draw(&chart, AREA);
    let (_, _, left, right) = plot(&drawing);
    let pitch = (right - left) / 4.0;
    let (first, last) = (left + pitch / 2.0, right - pitch / 2.0);
    // Its line runs from the middle of its first bucket to the middle of its last, each point at its bucket's middle.
    let amber = ink(Colour::Amber, 1.0);
    let line: Vec<_> = strokes(&drawing)
        .into_iter()
        .filter(|(.., color)| *color == amber)
        .collect();
    let ends = line.iter().flat_map(|(from, to, ..)| [from[0], to[0]]);
    let (least, most) = ends.fold((f32::MAX, f32::MIN), |(least, most), x| {
        (least.min(x), most.max(x))
    });
    assert!(
        (least - first).abs() < 1.5 && (most - last).abs() < 1.5,
        "{least} {most}"
    );
    // Its shading stays between them, and the shading above the target begins where the line crosses it, between the
    // middles of its second and third buckets.
    let within = |color: Rgba| {
        let shaded: Vec<f32> = quads(&drawing)
            .into_iter()
            .filter(|(_, filled)| *filled == color)
            .flat_map(|(corners, _)| corners.map(|corner| corner[0]))
            .collect();
        assert!(!shaded.is_empty());
        shaded
            .into_iter()
            .fold((f32::MAX, f32::MIN), |(least, most), x| {
                (least.min(x), most.max(x))
            })
    };
    let area = within(ink(Colour::Amber, AREA_ALPHA));
    assert!(
        (area.0 - first).abs() < 1.0 && (area.1 - last).abs() < 1.0,
        "{area:?}"
    );
    let above = within(ink(Colour::Red, SHADE_ALPHA));
    let crossing = left + pitch * 2.0;
    assert!(
        (above.0 - crossing).abs() < 2.0 && (above.1 - last).abs() < 1.0,
        "{above:?}"
    );
    // It is read as it is drawn: between the middles of its buckets, on the line.
    assert_eq!(chart.value_at(0, 2.0), Some(5.0));
    // Two series of bars stand side by side within each bucket, clear of the plot's edges.
    let mut pair = buckets();
    pair.series.push(Series::new(
        "errors",
        Colour::Red,
        SeriesStyle::Bars,
        vec![Some(1.0); 4],
    ));
    let drawing = draw(&pair, AREA);
    let (_, _, left, right) = plot(&drawing);
    let pitch = (right - left) / 4.0;
    assert_eq!(drawing.plot.as_ref().unwrap().stretches, 4);
    let errors = fills(&drawing, ink(Colour::Red, 1.0));
    assert_eq!(errors.len(), 4);
    for ((x, _, width, _), bucket) in errors.iter().zip(0..4) {
        // The second of two, in the right half of its group, in the middle of its bucket.
        assert!((width - pitch * BAR / 2.0).abs() < 1e-3, "{width}");
        assert!(
            (x - (left + pitch * (bucket as f32 + 0.5))).abs() < 1e-3,
            "{x}"
        );
    }
}

#[test]
fn a_step_on_a_chart_of_buckets_is_level_across_each_bucket_and_upright_at_their_edges() {
    // Eight buckets counting 0, 10, … 70, as bars, and the same again as a step over them.
    let values: Vec<Option<f32>> = (0..8).map(|index| Some(index as f32 * 10.0)).collect();
    let chart = Chart::new(8)
        .with_buckets(true)
        .with_axis(ValueAxis::new(Some(0.0), Some(80.0), ""))
        .with_series(Series::new(
            "requests",
            Colour::Teal,
            SeriesStyle::Bars,
            values.clone(),
        ))
        .with_series(Series::new(
            "limit",
            Colour::Amber,
            SeriesStyle::Step,
            values.clone(),
        ));
    let drawing = draw(&chart, AREA);
    let (_, _, left, right) = plot(&drawing);
    let pitch = (right - left) / 8.0;
    let plotted = drawing.plot.clone().unwrap();
    let amber = ink(Colour::Amber, 1.0);
    let step: Vec<_> = strokes(&drawing)
        .into_iter()
        .filter(|(.., color)| *color == amber)
        .collect();
    let (level, upright): (Vec<_>, Vec<_>) = step
        .iter()
        .partition(|(from, to, ..)| (from[1] - to[1]).abs() < 1e-3);
    // Level across each bucket, from where it begins to where it ends, at its value: where a step held from the
    // middle of each bucket to the next's changed level in the middle of each bar, and left the last half a bucket
    // with nothing but an upright.
    assert_eq!(level.len(), 8);
    for (bucket, (from, to, width, _)) in level.iter().enumerate() {
        let begins = left + pitch * bucket as f32;
        // Its ends overlap the uprights it meets by half its width, and no more.
        let reach = width / 2.0 + 1e-2;
        assert!((from[0] - begins).abs() <= reach, "{bucket}: {from:?}");
        assert!(
            (to[0] - (begins + pitch)).abs() <= reach,
            "{bucket}: {to:?}"
        );
        assert!((from[1] - plotted.y(bucket as f32 * 10.0)).abs() < 1e-3);
    }
    // From the plot's left edge to its right.
    assert!((level[0].0[0] - left).abs() < 1e-2, "{:?}", level[0]);
    assert!((level[7].1[0] - right).abs() < 1e-2, "{:?}", level[7]);
    // Upright where each bucket but the first begins, and nowhere else: never in the middle of a bar.
    assert_eq!(upright.len(), 7);
    for (edge, (from, to, ..)) in upright.iter().enumerate() {
        let x = left + pitch * (edge + 1) as f32;
        assert!(
            (from[0] - x).abs() < 1e-2 && (to[0] - x).abs() < 1e-2,
            "{edge}"
        );
    }
    assert!(dots(&drawing).iter().all(|(.., color)| *color != amber));
    // So each bar's top is under the step's level above it, all the way across the bar.
    let bars = fills(&drawing, ink(Colour::Teal, 1.0));
    assert_eq!(bars.len(), 7);
    for ((x, y, width, _), (from, to, ..)) in bars.iter().zip(&level[1..]) {
        assert!((y - from[1]).abs() < 1e-3);
        assert!(from[0] < *x && x + width < to[0]);
    }
    // And its readout reads the bucket the bars read, in the older half of a bucket and in its newer, both dots at
    // one place.
    for (at, value) in [(3.25, 30.0), (3.75, 30.0), (7.25, 70.0), (0.1, 0.0)] {
        let readout = super::readout::Readout::new(&chart, &plotted, at, (306.0, 180.0));
        assert_eq!(readout.lines[1].0, format!("requests {value}"), "{at}");
        assert_eq!(readout.lines[2].0, format!("limit {value}"), "{at}");
        assert_eq!(readout.dots.len(), 2);
        assert_eq!(readout.dots[0].0, [plotted.x(at), plotted.y(value)]);
        assert_eq!(readout.dots[0].0, readout.dots[1].0, "{at}");
    }
    // The same as instants is level from each point to the next, as ever: seven levels across the plot.
    let instants = draw(&chart.clone().with_buckets(false), AREA);
    let level: Vec<_> = strokes(&instants)
        .into_iter()
        .filter(|(from, to, _, color)| *color == amber && (from[1] - to[1]).abs() < 1e-3)
        .collect();
    assert_eq!(level.len(), 7);
    assert!((level[0].0[0] - left).abs() < 1e-2 && (level[6].1[0] - right).abs() < 1.0);
}

#[test]
fn a_step_on_a_chart_of_buckets_draws_a_bucket_alone_as_a_level_line_and_breaks_at_an_edge() {
    // Four buckets: the first alone before a gap, and the last two parted by a break.
    let chart = Chart::new(4)
        .with_buckets(true)
        .with_axis(ValueAxis::new(Some(0.0), Some(50.0), ""))
        .with_series(
            Series::new(
                "limit",
                Colour::Amber,
                SeriesStyle::Step,
                vec![Some(10.0), None, Some(30.0), Some(40.0)],
            )
            .with_breaks(vec![2]),
        );
    let drawing = draw(&chart, AREA);
    let (_, _, left, right) = plot(&drawing);
    let pitch = (right - left) / 4.0;
    let plotted = drawing.plot.clone().unwrap();
    let amber = ink(Colour::Amber, 1.0);
    // Each bucket with a value is a level line across it, a bucket alone too, where a point alone is a dot; nothing
    // across the gap, and no upright where the line breaks.
    assert!(dots(&drawing).iter().all(|(.., color)| *color != amber));
    let step: Vec<_> = strokes(&drawing)
        .into_iter()
        .filter(|(.., color)| *color == amber)
        .collect();
    assert_eq!(step.len(), 3);
    for ((from, to, ..), (bucket, value)) in
        step.iter().zip([(0.0, 10.0), (2.0, 30.0), (3.0, 40.0)])
    {
        assert!((from[0] - (left + pitch * bucket)).abs() < 1e-2, "{bucket}");
        assert!(
            (to[0] - (left + pitch * (bucket + 1.0))).abs() < 1e-2,
            "{bucket}"
        );
        assert_eq!((from[1], to[1]), (plotted.y(value), plotted.y(value)));
    }
    // Read as drawn: each its bucket's, and the gap a gap.
    for (at, value) in [
        (0.1, Some(10.0)),
        (1.5, None),
        (2.9, Some(30.0)),
        (3.0, Some(40.0)),
    ] {
        assert_eq!(chart.value_at(0, at), value, "{at}");
    }
}

#[test]
fn a_step_of_many_buckets_thinned_by_columns_still_runs_from_edge_to_edge() {
    // Eight step series over forty buckets, each changing at every bucket: more corners than each may take vertices,
    // so that each is thinned by columns.
    let mut chart =
        Chart::new(40)
            .with_buckets(true)
            .with_axis(ValueAxis::new(Some(0.0), Some(20.0), ""));
    for (index, colour) in Colour::SERIES.into_iter().enumerate() {
        let values = (0..40)
            .map(|point| Some(index as f32 * 2.0 + if point % 2 == 0 { 1.0 } else { 3.0 }))
            .collect();
        chart = chart.with_series(Series::new(
            format!("region {index}"),
            colour,
            SeriesStyle::Step,
            values,
        ));
    }
    let drawing = draw(&chart, AREA);
    let (_, _, left, right) = plot(&drawing);
    let pitch = (right - left) / 40.0;
    for series in &chart.series {
        let color = ink(series.colour, 1.0);
        let step: Vec<_> = strokes(&drawing)
            .into_iter()
            .filter(|(.., drawn)| *drawn == color)
            .collect();
        // Thinned: fewer parts than its 79 corners draw.
        assert!(step.len() < 70, "{}", step.len());
        // From where its first bucket begins to where its last ends, to within the half of its width by which a
        // level part overlaps an upright it meets, and never half a bucket short, over 3 font pixels.
        let ends = step.iter().flat_map(|(from, to, ..)| [from[0], to[0]]);
        let (least, most) = ends.fold((f32::MAX, f32::MIN), |(least, most), x| {
            (least.min(x), most.max(x))
        });
        assert!(pitch / 2.0 > 3.0);
        assert!((least - left).abs() < 1.0, "{least}");
        assert!((most - right).abs() < 1.0, "{most}");
        // Every upright where a bucket begins, never at the middle of one.
        for (from, to, ..) in &step {
            if (from[0] - to[0]).abs() < 1e-3 {
                let edge = (from[0] - left) / pitch;
                assert!((edge - edge.round()).abs() < 1e-2, "{edge}");
            }
        }
    }
}

#[test]
fn shading_to_a_step_on_a_chart_of_buckets_is_level_across_each_bucket() {
    // Replicas ready in each of four buckets, 2, 8, not measured and 8, as a step, shaded where they are above a
    // target of 5.
    let level = |values: [Option<f32>; 4], style: SeriesStyle, colour: Colour| {
        Series::new("ready", colour, style, values.to_vec())
    };
    let chart = Chart::new(4)
        .with_buckets(true)
        .with_axis(ValueAxis::new(Some(0.0), Some(10.0), ""))
        .with_series(level(
            [Some(2.0), Some(8.0), None, Some(8.0)],
            SeriesStyle::Step,
            Colour::Green,
        ))
        .with_reference(Reference::new(5.0, "target", Colour::White))
        .with_shade(Shade::new(
            Edge::Reference { index: 0 },
            Edge::Series { index: 0 },
            true,
            Colour::Red,
        ));
    let drawing = draw(&chart, AREA);
    let (_, _, left, right) = plot(&drawing);
    let pitch = (right - left) / 4.0;
    let plotted = drawing.plot.clone().unwrap();
    // How far across the quads of `color` reach within the buckets from `from` to `to`, none of them outside those.
    let shaded = |drawing: &Drawing, color: Rgba| -> Vec<(f32, f32)> {
        quads(drawing)
            .into_iter()
            .filter(|(_, filled)| *filled == color)
            .map(|(corners, _)| {
                let xs = corners.map(|corner| corner[0]);
                (
                    xs.into_iter().fold(f32::MAX, f32::min),
                    xs.into_iter().fold(f32::MIN, f32::max),
                )
            })
            .collect()
    };
    let red = shaded(&drawing, ink(Colour::Red, SHADE_ALPHA));
    assert!(!red.is_empty());
    // Shaded across the whole of the second bucket and of the fourth, to the plot's right edge, and nowhere in the
    // first, below the target, or the third, a gap: where the step is drawn above the target, not half a bucket on.
    for (bucket, above) in [(0.0, false), (1.0, true), (2.0, false), (3.0, true)] {
        let (begins, ends) = (left + pitch * bucket, left + pitch * (bucket + 1.0));
        let within: Vec<_> = red
            .iter()
            .filter(|(from, to)| *to > begins + 1.0 && *from < ends - 1.0)
            .collect();
        assert_eq!(!within.is_empty(), above, "{bucket}: {red:?}");
        if above {
            let from = within.iter().map(|span| span.0).fold(f32::MAX, f32::min);
            let to = within.iter().map(|span| span.1).fold(f32::MIN, f32::max);
            assert!((from - begins).abs() < 1.0, "{bucket}: {from}");
            assert!((to - ends).abs() < 1.0, "{bucket}: {to}");
        }
    }
    // Level, from the target up to the step, to within the sliver a piece ends with where the gap closes.
    for (corners, _) in quads(&drawing) {
        assert_eq!(corners[0][1], corners[1][1]);
        assert!((corners[0][1] - plotted.y(8.0)).abs() < 3.0, "{corners:?}");
        assert!((corners[2][1] - plotted.y(5.0)).abs() < 0.5, "{corners:?}");
    }
    // Between a step and a line, nothing is shaded before the middle of the first bucket or after the middle of the
    // last, where the line is not drawn, though the step is.
    let chart = Chart::new(4)
        .with_buckets(true)
        .with_axis(ValueAxis::new(Some(0.0), Some(10.0), ""))
        .with_series(level([Some(8.0); 4], SeriesStyle::Step, Colour::Green))
        .with_series(level([Some(2.0); 4], SeriesStyle::Line, Colour::Blue))
        .with_shade(Shade::new(
            Edge::Series { index: 1 },
            Edge::Series { index: 0 },
            false,
            Colour::Amber,
        ));
    let drawing = draw(&chart, AREA);
    let amber = shaded(&drawing, ink(Colour::Amber, SHADE_ALPHA));
    let from = amber.iter().map(|span| span.0).fold(f32::MAX, f32::min);
    let to = amber.iter().map(|span| span.1).fold(f32::MIN, f32::max);
    assert!((from - (left + pitch / 2.0)).abs() < 1.0, "{from}");
    assert!((to - (right - pitch / 2.0)).abs() < 1.0, "{to}");
}

#[test]
fn shading_to_bars_on_a_chart_of_buckets_is_level_across_each_bucket_as_the_bars_are_drawn() {
    // The requests in each of four buckets, 2, 4, 6 and 8, as bars, under a limit of 5 as a step, the room left under
    // the limit shaded.
    let level = |name: &str, values: [f32; 4], style: SeriesStyle, colour: Colour| {
        Series::new(name, colour, style, values.map(Some).to_vec())
    };
    let chart = Chart::new(4)
        .with_buckets(true)
        .with_axis(ValueAxis::new(Some(0.0), Some(10.0), ""))
        .with_series(level(
            "requests",
            [2.0, 4.0, 6.0, 8.0],
            SeriesStyle::Bars,
            Colour::Teal,
        ))
        .with_series(level("limit", [5.0; 4], SeriesStyle::Step, Colour::Amber))
        .with_shade(Shade::new(
            Edge::Series { index: 0 },
            Edge::Series { index: 1 },
            true,
            Colour::Green,
        ));
    let drawing = draw(&chart, AREA);
    let (_, _, left, right) = plot(&drawing);
    let pitch = (right - left) / 4.0;
    let plotted = drawing.plot.clone().unwrap();
    // Each quad of `color`: from where to where across, and its top and bottom at its left and right.
    let shaded = |drawing: &Drawing, color: Rgba| -> Vec<[f32; 6]> {
        quads(drawing)
            .into_iter()
            .filter(|(_, filled)| *filled == color)
            .map(|(corners, _)| {
                [
                    corners[0][0].min(corners[2][0]),
                    corners[1][0].max(corners[3][0]),
                    corners[0][1],
                    corners[1][1],
                    corners[2][1],
                    corners[3][1],
                ]
            })
            .collect()
    };
    let green = shaded(&drawing, ink(Colour::Green, SHADE_ALPHA));
    // From the plot's left edge, where the first bar's bucket begins, to where the third begins, whose bar is above
    // the limit: not from the middle of the first bucket, half a bucket short.
    let from = green.iter().map(|quad| quad[0]).fold(f32::MAX, f32::min);
    let to = green.iter().map(|quad| quad[1]).fold(f32::MIN, f32::max);
    assert!((from - left).abs() < 1.0, "{from}");
    assert!((to - (left + 2.0 * pitch)).abs() < 1.5, "{to}");
    // Within each bucket, level from the top of its bar to the limit, not sloping to the next bar's.
    let mut within = [0, 0];
    for [from, to, top_left, top_right, bottom_left, bottom_right] in green {
        for (bucket, bar) in [(0, 2.0), (1, 4.0)] {
            let begins = left + pitch * bucket as f32;
            // But for a piece that reaches the edge where the next bucket begins, which is the next bucket's there.
            if from >= begins && to < begins + pitch - 0.01 {
                within[bucket] += 1;
                assert_eq!((top_left, bottom_left), (top_right, bottom_right));
                assert!(
                    (top_left - plotted.y(5.0)).abs() < 0.5,
                    "{bucket}: {top_left}"
                );
                assert!(
                    (bottom_left - plotted.y(bar)).abs() < 0.5,
                    "{bucket}: {bottom_left}"
                );
            }
        }
    }
    assert!(within[0] > 8 && within[1] > 8, "{within:?}");
    // Bars alone, above a target of 5, are shaded so too: across the whole of each bucket whose bar is above it.
    let chart = Chart::new(4)
        .with_buckets(true)
        .with_axis(ValueAxis::new(Some(0.0), Some(10.0), ""))
        .with_series(level(
            "requests",
            [2.0, 8.0, 2.0, 8.0],
            SeriesStyle::Bars,
            Colour::Teal,
        ))
        .with_reference(Reference::new(5.0, "target", Colour::White))
        .with_shade(Shade::new(
            Edge::Reference { index: 0 },
            Edge::Series { index: 0 },
            true,
            Colour::Red,
        ));
    let red = shaded(&draw(&chart, AREA), ink(Colour::Red, SHADE_ALPHA));
    for (bucket, above) in [(0.0, false), (1.0, true), (2.0, false), (3.0, true)] {
        let (begins, ends) = (left + pitch * bucket, left + pitch * (bucket + 1.0));
        let within: Vec<_> = red
            .iter()
            .filter(|quad| quad[1] > begins + 1.0 && quad[0] < ends - 1.0)
            .collect();
        assert_eq!(!within.is_empty(), above, "{bucket}: {red:?}");
        if above {
            let from = within.iter().map(|quad| quad[0]).fold(f32::MAX, f32::min);
            let to = within.iter().map(|quad| quad[1]).fold(f32::MIN, f32::max);
            assert!((from - begins).abs() < 1.0, "{bucket}: {from}");
            assert!((to - ends).abs() < 1.0, "{bucket}: {to}");
        }
    }
    // The same bars as instants are shaded between their points, as before.
    let instants = shaded(
        &draw(&chart.clone().with_buckets(false), AREA),
        ink(Colour::Red, SHADE_ALPHA),
    );
    assert!(instants.iter().any(|quad| quad[2] != quad[3]));
    // Bars of more buckets than are drawn a bar each are shaded to the bar drawn, the one of its stretch farthest
    // from the base: 256 buckets of 1 and 9 by turns are 128 bars of 9, shaded above the target all the way across.
    let many = Chart::new(256)
        .with_buckets(true)
        .with_axis(ValueAxis::new(Some(0.0), Some(10.0), ""))
        .with_series(Series::new(
            "requests",
            Colour::Teal,
            SeriesStyle::Bars,
            (0..256)
                .map(|index| Some(if index % 2 == 0 { 1.0 } else { 9.0 }))
                .collect(),
        ))
        .with_reference(Reference::new(5.0, "target", Colour::White))
        .with_shade(Shade::new(
            Edge::Reference { index: 0 },
            Edge::Series { index: 0 },
            true,
            Colour::Red,
        ));
    let drawing = draw(&many, WIDE);
    let (_, _, left, right) = plot(&drawing);
    assert_eq!(drawing.plot.as_ref().unwrap().stretches, LINE_VERTICES);
    let red = shaded(&drawing, ink(Colour::Red, SHADE_ALPHA));
    let across: f32 = red.iter().map(|quad| quad[1] - quad[0]).sum();
    assert!(across > (right - left) * 0.98, "{across}");
}

#[test]
fn a_thinned_line_on_a_chart_of_buckets_reads_each_bucket_s_own_value_where_it_is_not_drawn() {
    // A line over 256 buckets, up and down at every one, more points than it is drawn with, and one bucket missing.
    let values: Vec<Option<f32>> = (0..256)
        .map(|index| {
            (index != 100).then_some(if index % 2 == 0 { 2.0 } else { 6.0 } + index as f32 / 100.0)
        })
        .collect();
    let chart = Chart::new(256)
        .with_buckets(true)
        .with_axis(ValueAxis::new(Some(0.0), Some(10.0), ""))
        .with_series(Series::new(
            "p99",
            Colour::Amber,
            SeriesStyle::Line,
            values.clone(),
        ));
    let drawing = draw(&chart, WIDE);
    let plotted = drawing.plot.clone().unwrap();
    // Thinned, and drawn from the middle of its first bucket to the middle of its last.
    let (_, runs) = &plotted.thinned[0];
    let pitch = plotted.width / 256.0;
    assert!((runs[0][0][0] - (plotted.left + pitch / 2.0)).abs() < 1e-2);
    let read = |at: f32| {
        let readout = super::readout::Readout::new(&chart, &plotted, at, (1300.0, 180.0));
        (readout.lines[1].0.clone(), readout.dots.clone())
    };
    let amber = ink(Colour::Amber, 1.0);
    // In the oldest half bucket and the newest, and beside the missing bucket, where nothing of it is drawn, it
    // reads the bucket pointed at, its dot level with that bucket's point; in the missing bucket, no data.
    for (at, bucket) in [
        (0.0, 0),
        (0.3, 0),
        (255.7, 255),
        (256.0, 255),
        (99.8, 99),
        (101.2, 101),
    ] {
        let value = tomori_protocol::chart::rounded(values[bucket].unwrap()).unwrap();
        assert_eq!(
            read(at),
            (
                format!("p99 {value}"),
                vec![([plotted.x(at), plotted.y(value)], amber)]
            ),
            "{at}"
        );
        assert_eq!(chart.value_at(0, at), Some(value), "{at}");
    }
    assert_eq!(read(100.5), ("p99 no data".to_owned(), Vec::new()));
    // Where it is drawn, it is read on the line drawn.
    let (said, dots) = read(50.5);
    assert_eq!(said, format!("p99 {}", chart.value_at(0, 50.5).unwrap()));
    assert_eq!(dots.len(), 1);
    // The same line as instants reads no data where a thinned line draws nothing, as before: beside its missing
    // point.
    let instants = chart.clone().with_buckets(false);
    let plotted = draw(&instants, WIDE).plot.unwrap();
    let readout = super::readout::Readout::new(&instants, &plotted, 99.5, (1300.0, 180.0));
    assert_eq!(readout.lines[1].0, "p99 no data");
}

/// The value of `series` farthest from zero among its points from `from` to `to`.
fn farthest(series: &Series, from: usize, to: usize) -> f32 {
    series.values[from..to]
        .iter()
        .flatten()
        .copied()
        .fold(
            0.0,
            |far: f32, value| if value.abs() > far.abs() { value } else { far },
        )
}

#[test]
fn more_than_128_buckets_are_drawn_a_bar_to_each_stretch_of_them_and_read_as_drawn() {
    // 256 buckets, each counting more than the last, and 200, which 128 stretches do not divide.
    for points in [256_usize, 200] {
        let chart = Chart::new(points as u32)
            .with_buckets(true)
            .with_axis(ValueAxis::new(Some(0.0), Some(300.0), ""))
            .with_series(Series::new(
                "requests",
                Colour::Teal,
                SeriesStyle::Bars,
                (0..points)
                    .map(|index| Some(1.0 + ((index * 37) % 251) as f32))
                    .collect(),
            ));
        let drawing = draw(&chart, WIDE);
        let (_, _, left, right) = plot(&drawing);
        let plotted = drawing.plot.clone().unwrap();
        assert_eq!(plotted.steps, points as u32);
        assert_eq!(plotted.stretches, LINE_VERTICES);
        assert_eq!(bar_stretches(&chart, right - left), LINE_VERTICES);
        // A step for each bucket, the plot as many wide: a bar for each stretch, across the buckets of its stretch and
        // no others, as tall as the farthest of them from the base, the first clear of the plot's left edge and the
        // last of its right.
        let pitch = (right - left) / points as f32;
        let bars = fills(&drawing, ink(Colour::Teal, 1.0));
        assert_eq!(bars.len(), LINE_VERTICES);
        for (stretch, (x, y, width, _)) in bars.iter().enumerate() {
            let part = stretch * points / LINE_VERTICES..(stretch + 1) * points / LINE_VERTICES;
            let (begins, ends) = (
                left + pitch * part.start as f32,
                left + pitch * part.end as f32,
            );
            assert!((width - pitch * part.len() as f32 * BAR).abs() < 1e-2);
            assert!(
                (x + width / 2.0 - (begins + ends) / 2.0).abs() < 1e-2,
                "{stretch}"
            );
            assert!(*x > begins && x + width < ends, "{stretch}");
            let value = farthest(&chart.series[0], part.start, part.end);
            assert!((y - plotted.y(value)).abs() < 1e-2, "{stretch}");
            // Anywhere in any of its buckets, its readout reads that bar, as the server reads it for the agent.
            for bucket in part {
                for within in [0.0, 0.25, 0.5, 0.99] {
                    let at = bucket as f32 + within;
                    assert_eq!(
                        bar_at(&chart, 0, at, plotted.stretches),
                        Some(value),
                        "{at}"
                    );
                    assert_eq!(chart.value_at(0, at), Some(value), "{at}");
                }
            }
        }
    }
    // A chart of instants of 181 points, 15 minutes at 5 seconds, is read as its bars are drawn too, each stretch of
    // one point or two.
    let chart = Chart::new(181).with_series(Series::new(
        "admitted",
        Colour::Teal,
        SeriesStyle::Bars,
        (0..181).map(|index| Some(1.0 + index as f32)).collect(),
    ));
    let plotted = draw(&chart, AREA).plot.unwrap();
    assert_eq!(plotted.stretches, LINE_VERTICES);
    for point in 0..181 {
        assert_eq!(
            bar_at(&chart, 0, point as f32, plotted.stretches),
            chart.value_at(0, point as f32),
            "{point}"
        );
    }
}

#[test]
fn several_series_of_bars_on_a_chart_of_buckets_are_thinned_to_groups_across_whole_buckets() {
    // Three series over 96 buckets in a standard slot, and over 100 in a wider one, where the stretches they are
    // thinned to do not divide the buckets.
    let wider = Area {
        width: 380.0,
        ..AREA
    };
    let mut uneven = false;
    for (points, area) in [(96_usize, AREA), (100, wider)] {
        let mut chart = Chart::new(points as u32)
            .with_buckets(true)
            .with_axis(ValueAxis::new(Some(0.0), Some(400.0), ""));
        for (index, colour) in Colour::SERIES.into_iter().take(3).enumerate() {
            chart = chart.with_series(Series::new(
                format!("region {index}"),
                colour,
                SeriesStyle::Bars,
                (0..points)
                    .map(|point| Some(1.0 + ((point * 37 + index * 11) % 251) as f32))
                    .collect(),
            ));
        }
        let drawing = draw(&chart, area);
        let (_, _, left, right) = plot(&drawing);
        let plotted = drawing.plot.clone().unwrap();
        let pitch = (right - left) / points as f32;
        // Thinned to as many stretches as give each bar its two font pixels where a bucket is a whole step of the
        // plot's width: more than one bucket to a stretch.
        let stretches = plotted.stretches;
        assert_eq!(stretches, bar_stretches(&chart, right - left));
        assert!(stretches > 1 && stretches < points / 2, "{stretches}");
        assert!((points / stretches) as f32 * pitch * BAR >= BAR_WIDTH * 3.0);
        assert!((points / (stretches + 1)) as f32 * pitch * BAR < BAR_WIDTH * 3.0);
        uneven |= points % stretches != 0;
        for stretch in 0..stretches {
            let part = stretch * points / stretches..(stretch + 1) * points / stretches;
            let (begins, ends) = (
                left + pitch * part.start as f32,
                left + pitch * part.end as f32,
            );
            // Its three bars, in order, side by side, a group in the middle of its buckets and within them, clear of
            // the plot's edges.
            let group = pitch * part.len() as f32 * BAR;
            for (place, series) in chart.series.iter().enumerate() {
                let (x, y, width, _) = fills(&drawing, ink(series.colour, 1.0))[stretch];
                assert!(width >= BAR_WIDTH - 1e-2, "{width}");
                assert!((width - group / 3.0).abs() < 1e-2, "{width}");
                let starts = (begins + ends) / 2.0 - group / 2.0 + width * place as f32;
                assert!((x - starts).abs() < 1e-2, "{stretch}: {place}: {x}");
                assert!(x > begins && x + width < ends, "{stretch}: {place}");
                // As tall as the farthest from the base of its buckets, which its readout reads anywhere in them.
                let value = farthest(series, part.start, part.end);
                assert!((y - plotted.y(value)).abs() < 1e-2, "{stretch}: {place}");
                for bucket in part.clone() {
                    let at = bucket as f32 + 0.25;
                    assert_eq!(bar_at(&chart, place, at, stretches), Some(value), "{at}");
                }
            }
        }
        let readout = super::readout::Readout::new(&chart, &plotted, 50.25, (400.0, 180.0));
        for (place, series) in chart.series.iter().enumerate() {
            let stretch = (0..stretches)
                .find(|stretch| 50 < (stretch + 1) * points / stretches)
                .unwrap();
            let value = farthest(
                series,
                stretch * points / stretches,
                (stretch + 1) * points / stretches,
            );
            assert_eq!(readout.dots[place].0, [plotted.x(50.25), plotted.y(value)]);
        }
    }
    assert!(uneven);
}

#[test]
fn a_legend_of_eight_series_wraps_onto_a_second_row_and_says_how_many_more_do_not_fit() {
    let plain = |rows: &[Vec<Cell>]| {
        rows.iter()
            .map(|row| crate::ui_text::plain(row))
            .collect::<Vec<_>>()
    };
    let chart = fixtures::regions();
    // In a standard slot, as many as fit in two rows, then how many more.
    let slot = legend(&chart, 34);
    assert_eq!(
        plain(&slot),
        [
            "── eu-west-1 112  ── us-east-1 161",
            "── ap-south-1 324  +5",
        ]
    );
    // In a wide slot, every series whole, each key a line in its colour, two dashes for a dashed one, and its limit
    // where it fits.
    let wide = legend(&chart, 140);
    assert_eq!(wide.len(), 2);
    let said = plain(&wide).join("  ");
    for name in chart.series.iter().map(|series| series.name.as_str()) {
        assert!(said.contains(name), "{said}");
    }
    assert!(
        said.contains("── us-west-2") && said.contains("── eu-central-1"),
        "{said}"
    );
    assert!(
        said.contains("─ ─ ap-northeast-1") && said.contains("── af-south-1"),
        "{said}"
    );
    assert!(wide.iter().all(|row| row.len() <= 140));
    // Floating, or wide enough for all in a row, one row with its limit.
    let row = legend(&chart, 400);
    assert_eq!(row.len(), 1);
    assert!(crate::ui_text::plain(&row[0]).ends_with("limit 1.0k"));
    // However narrow, never more than two rows, none wider than the legend.
    for columns in 1..60 {
        let rows = legend(&chart, columns);
        assert!(rows.len() <= LEGEND_ROWS, "{columns}");
        assert!(
            rows.iter().all(|row| row.len() <= columns),
            "{columns}: {:?}",
            plain(&rows)
        );
    }
    assert_eq!(plain(&legend(&chart, 1)), ["…", "…"]);
}
