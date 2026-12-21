//! Sample animation or scripted state-machine frames without modifying the document.

use super::sm_render::{self, RenderSmArg, SmStep};
use super::{ToolResult, args};
use crate::{EditError, Editor, render};
use serde::Deserialize;
use serde_json::{Value as Json, json};
use vbie_raster::Pixmap;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Output {
    Report,
    Strip,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Verify {
    animation: Option<u32>,
    times: Option<Vec<f32>>,
    machine: Option<String>,
    steps: Option<Vec<SmStep>>,
    width: u32,
    height: u32,
    threshold_permille: Option<u16>,
    output: Option<Output>,
}

pub(super) fn call(editor: &mut Editor, value: &Json) -> Result<ToolResult, EditError> {
    let input: Verify = args(value)?;
    let threshold = input.threshold_permille.unwrap_or(50);
    let count = match (&input.times, &input.steps) {
        (Some(times), None) if input.machine.is_none() => times.len(),
        (None, Some(steps)) if input.animation.is_none() => steps.len(),
        _ => {
            return Err(EditError::Render(
                "verify_motion requires either times or steps".into(),
            ));
        }
    };
    if !(2..=16).contains(&count) || input.width == 0 || input.height == 0 || threshold > 1000 {
        return Err(EditError::Render("verify_motion requires 2..=16 frames, positive dimensions and thresholdPermille within 0..=1000".into()));
    }
    let total_width = u64::from(input.width) * count as u64 + count as u64 - 1;
    if total_width > 8192
        || u64::from(input.height) > 8192
        || total_width * u64::from(input.height) > 1024 * 1024
    {
        return Err(EditError::Render(
            "verify_motion strip exceeds the one megapixel budget".into(),
        ));
    }
    let image = if let Some(steps) = input.steps {
        sm_render::render(
            editor,
            RenderSmArg {
                machine: input.machine,
                steps,
                width: input.width,
                height: input.height,
            },
            true,
        )?
    } else {
        render::strip_at_times(
            &editor.doc,
            &mut editor.preview,
            input.animation,
            input.times.as_deref().unwrap_or_default(),
            input.width,
            input.height,
        )?
    };
    match input.output.unwrap_or(Output::Report) {
        Output::Report => Ok(ToolResult::Json(report(
            &image,
            count,
            input.width,
            threshold,
        ))),
        Output::Strip => image
            .encode_png()
            .map(ToolResult::Png)
            .map_err(|error| EditError::Render(error.to_string())),
    }
}

pub(super) fn frame_diff_permille(a: &Pixmap, b: &Pixmap) -> u64 {
    let left = a.data();
    let right = b.data();
    if left.is_empty() || left.len() != right.len() {
        return 0;
    }
    let sum: u64 = left
        .iter()
        .zip(right)
        .map(|(&x, &y)| u64::from(x.abs_diff(y)))
        .sum();
    let denominator = left.len() as u64 * 255;
    (sum * 1000 + denominator / 2) / denominator
}

fn report(strip: &Pixmap, count: usize, width: u32, threshold: u16) -> Json {
    let width = width as usize * 4;
    let step = width + 4;
    let stride = strip.width() as usize * 4;
    let mut sums = vec![0_u64; count - 1];
    for row in strip.data().chunks_exact(stride) {
        for (index, sum) in sums.iter_mut().enumerate() {
            let start = index * step;
            let left = &row[start..start + width];
            let right = &row[start + step..start + step + width];
            *sum += left
                .iter()
                .zip(right)
                .map(|(&a, &b)| u64::from(a.abs_diff(b)))
                .sum::<u64>();
        }
    }
    let denominator = u64::from(strip.height()) * width as u64 * 255;
    let deltas: Vec<_> = sums
        .into_iter()
        .map(|sum| (sum * 1000 + denominator / 2) / denominator)
        .collect();
    let jumps: Vec<_> = deltas
        .iter()
        .enumerate()
        .filter(|&(_, delta)| *delta > u64::from(threshold))
        .map(|(i, delta)| json!({"from":i, "to":i + 1, "deltaPermille":delta}))
        .collect();
    json!({"frames":count, "thresholdPermille":threshold, "deltasPermille":deltas, "jumps":jumps})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_mean_channel_delta_without_counting_strip_dividers() {
        let mut strip = Pixmap::new(3, 1).unwrap();
        strip
            .data_mut()
            .copy_from_slice(&[255, 0, 0, 255, 32, 32, 32, 255, 0, 0, 0, 255]);
        assert_eq!(
            report(&strip, 2, 1, 249),
            json!({
                "frames":2, "thresholdPermille":249, "deltasPermille":[250],
                "jumps":[{"from":0,"to":1,"deltaPermille":250}]
            })
        );
        assert_eq!(report(&strip, 2, 1, 250)["jumps"], json!([]));
    }
}
