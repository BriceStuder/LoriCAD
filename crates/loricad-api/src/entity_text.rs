//! Read-side wire forms of the two text entities.

use loricad_core::mtext::MTextAttachment;
use loricad_core::{MText, SingleLineText};

use crate::entity::{bounded, num, GeometryDto};

pub(crate) fn mtext(text: &MText) -> GeometryDto {
    let (contents, contents_truncated) = bounded(&text.contents);
    GeometryDto::Mtext {
        insertion: text.insertion.into(),
        direction: text.direction.into(),
        nominal_height: num(text.nominal_height),
        reference_width: num(text.reference_width),
        attachment: attachment_name(text.attachment).to_owned(),
        style_id: text.style.0.to_string(),
        contents,
        contents_truncated,
    }
}

pub(crate) fn single_line(text: &SingleLineText) -> GeometryDto {
    let (contents, contents_truncated) = bounded(&text.contents);
    GeometryDto::Text {
        position: text.placement.position.into(),
        alignment_mode: text
            .alignment
            .map(|a| format!("{:?}", a.mode).to_ascii_lowercase()),
        alignment_end: text.alignment.map(|a| a.second.into()),
        height: num(text.placement.height),
        rotation: num(text.placement.rotation),
        horizontal: format!("{:?}", text.placement.horizontal).to_ascii_lowercase(),
        vertical: format!("{:?}", text.placement.vertical).to_ascii_lowercase(),
        style_id: text.placement.style.0.to_string(),
        contents,
        contents_truncated,
    }
}

pub(crate) fn attachment_name(a: MTextAttachment) -> &'static str {
    match a {
        MTextAttachment::TopLeft => "top_left",
        MTextAttachment::TopCenter => "top_center",
        MTextAttachment::TopRight => "top_right",
        MTextAttachment::MiddleLeft => "middle_left",
        MTextAttachment::MiddleCenter => "middle_center",
        MTextAttachment::MiddleRight => "middle_right",
        MTextAttachment::BottomLeft => "bottom_left",
        MTextAttachment::BottomCenter => "bottom_center",
        MTextAttachment::BottomRight => "bottom_right",
    }
}

/// The attachment a wire name stands for (`"top_left"`...).
pub(crate) fn attachment_of(name: &str) -> Result<MTextAttachment, crate::ApiError> {
    (1..=9)
        .filter_map(MTextAttachment::from_code)
        .find(|a| attachment_name(*a) == name)
        .ok_or_else(|| {
            crate::ApiError::new(
                crate::ErrorCode::InvalidGeometry,
                format!("unknown attachment {name:?}, e.g. \"top_left\""),
            )
        })
}
