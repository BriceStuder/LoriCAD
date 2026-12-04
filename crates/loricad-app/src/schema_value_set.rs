//! A parameter's value set as text, for its row in the Properties panel:
//! `Any`, a list `1, 2, 3`, or a range `0 to 10` with an optional
//! `step 2`. `scale` turns stored values into shown ones (degrees for an
//! angle, which is stored in radians, 1 otherwise).

use loricad_core::block::DynamicValueSet;

fn number(v: f64) -> String {
    ((v * 1e6).round() / 1e6).to_string()
}

pub fn format(set: &DynamicValueSet, scale: f64) -> String {
    match set {
        DynamicValueSet::Any => "Any".to_owned(),
        DynamicValueSet::List(values) => values
            .iter()
            .map(|v| number(v * scale))
            .collect::<Vec<_>>()
            .join(", "),
        DynamicValueSet::Range {
            min,
            max,
            increment,
        } => {
            let range = format!("{} to {}", number(min * scale), number(max * scale));
            match increment {
                Some(step) => format!("{range} step {}", number(step * scale)),
                None => range,
            }
        }
    }
}

fn read(text: &str) -> Option<f64> {
    let v: f64 = text.trim().parse().ok()?;
    v.is_finite().then_some(v)
}

/// The set `text` says, in stored units; `None` when it does not read (the
/// set itself may still be refused, see `DynamicValueSet::is_valid`).
pub fn parse(text: &str, scale: f64) -> Option<DynamicValueSet> {
    let text = text.trim().to_lowercase();
    if matches!(text.as_str(), "" | "any" | "none") {
        return Some(DynamicValueSet::Any);
    }
    if let Some((min, rest)) = text.split_once(" to ") {
        let (max, step) = match rest.split_once(" step ") {
            Some((max, step)) => (max, Some(read(step)? / scale)),
            None => (rest, None),
        };
        return Some(DynamicValueSet::Range {
            min: read(min)? / scale,
            max: read(max)? / scale,
            increment: step,
        });
    }
    let mut values = text
        .split(',')
        .map(|v| read(v).map(|v| v / scale))
        .collect::<Option<Vec<f64>>>()?;
    values.sort_by(f64::total_cmp);
    values.dedup_by(|a, b| (*a - *b).abs() <= 1e-9);
    Some(DynamicValueSet::List(values))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_set_reads_back_as_it_was_written() {
        let sets = [
            DynamicValueSet::Any,
            DynamicValueSet::List(vec![1.0, 2.5, 4.0]),
            DynamicValueSet::Range {
                min: 0.0,
                max: 10.0,
                increment: Some(2.0),
            },
            DynamicValueSet::Range {
                min: 1.0,
                max: 3.0,
                increment: None,
            },
        ];
        for set in sets {
            assert_eq!(parse(&format(&set, 1.0), 1.0), Some(set));
        }
    }

    #[test]
    fn typed_text_is_read_loosely_and_an_angle_is_stored_in_radians() {
        assert_eq!(parse(" ANY ", 1.0), Some(DynamicValueSet::Any));
        assert_eq!(parse("", 1.0), Some(DynamicValueSet::Any));
        assert_eq!(
            parse("4, 2, 4, 3", 1.0),
            Some(DynamicValueSet::List(vec![2.0, 3.0, 4.0]))
        );
        let turned = parse("0 to 90 step 45", 180.0 / std::f64::consts::PI);
        let Some(DynamicValueSet::Range { max, increment, .. }) = turned else {
            panic!("a range");
        };
        assert!((max - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        assert!((increment.unwrap() - std::f64::consts::FRAC_PI_4).abs() < 1e-12);
        for bad in ["1, x", "1 to", "a to b", "1 to 2 step"] {
            assert_eq!(parse(bad, 1.0), None, "{bad}");
        }
    }
}
