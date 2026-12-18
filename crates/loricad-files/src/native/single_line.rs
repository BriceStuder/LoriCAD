//! The native format's description of single-line text.

use loricad_core::{SingleLineText, TextAlignment, TextAlignmentMode};
use serde::{Deserialize, Serialize};

use super::attribute::{AttributeTextDto, DataFieldDto};
use super::entity::{from_point, invalid, point, PointDto};
use crate::FileError;

#[derive(Serialize, Deserialize)]
pub(super) struct SingleLineTextDto {
    contents: String,
    placement: AttributeTextDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    alignment: Option<TextAlignmentDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    baseline_offset: Option<f64>,
    /// The data fields the contents' markers point at.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "super::limits::field_items"
    )]
    fields: Vec<DataFieldDto>,
}

#[derive(Serialize, Deserialize)]
struct TextAlignmentDto {
    mode: TextAlignmentModeDto,
    second: PointDto,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum TextAlignmentModeDto {
    Align,
    Fit,
}

impl SingleLineTextDto {
    pub(super) fn of(text: &SingleLineText) -> Self {
        Self {
            contents: text.contents.clone(),
            placement: AttributeTextDto::of(&text.placement),
            baseline_offset: text.baseline_offset,
            fields: text.fields.iter().map(DataFieldDto::of).collect(),
            alignment: text.alignment.map(|a| TextAlignmentDto {
                mode: match a.mode {
                    TextAlignmentMode::Align => TextAlignmentModeDto::Align,
                    TextAlignmentMode::Fit => TextAlignmentModeDto::Fit,
                },
                second: point(a.second),
            }),
        }
    }

    pub(super) fn text(&self) -> Result<SingleLineText, FileError> {
        let alignment = self
            .alignment
            .as_ref()
            .map(|a| -> Result<TextAlignment, FileError> {
                Ok(TextAlignment {
                    mode: match a.mode {
                        TextAlignmentModeDto::Align => TextAlignmentMode::Align,
                        TextAlignmentModeDto::Fit => TextAlignmentMode::Fit,
                    },
                    second: from_point(a.second)?,
                })
            })
            .transpose()?;
        let text = SingleLineText {
            contents: self.contents.clone(),
            placement: self.placement.text()?,
            alignment,
            baseline_offset: self.baseline_offset,
            fields: self.fields.iter().map(DataFieldDto::field).collect(),
        };
        text.validate()
            .or_else(|why| invalid(format!("single-line text is not valid: {why}")))?;
        Ok(text)
    }
}
