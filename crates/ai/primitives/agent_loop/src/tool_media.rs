//! Explicit native media presentation at the agent adapter boundary.
use ai_toolset::transient_media::{showed_transient_images, take_transient_images};
use rig_agent::tool::{ToolExecutionError, ToolOutput};
use rig_core::{
    OneOrMany,
    message::{DocumentSourceKind, Image, ImageMediaType, ToolResultContent},
};
use serde_json::Value;

/// Only an explicit, top-level tool media contract is promoted: transient
/// images, or the persisted `modelMedia` RenderCanvas uses. Nested scene or
/// retrieved content never becomes model media and URLs are never fetched here.
pub(crate) fn model_output(mut value: Value) -> Result<ToolOutput, ToolExecutionError> {
    let transient = take_transient_images(&mut value)
        .map_err(|error| ToolExecutionError::other(error.to_string()))?;
    if !transient.is_empty() {
        let mut content = vec![ToolResultContent::json(value)];
        content.extend(transient.into_iter().map(png_block));
        return Ok(ToolOutput::content(
            OneOrMany::many(content)
                .map_err(|error| ToolExecutionError::other(error.to_string()))?,
        ));
    }
    let Some(media) = value
        .as_object_mut()
        .and_then(|map| map.remove("modelMedia"))
    else {
        return Ok(ToolOutput::json(value));
    };
    let images = media
        .as_array()
        .ok_or_else(|| ToolExecutionError::other("Invalid model media result"))?;
    if images.len() > 2 {
        return Err(ToolExecutionError::other("Too many tool images"));
    }
    let mut content = vec![ToolResultContent::json(value)];
    for image in images {
        let data = image
            .get("data")
            .and_then(Value::as_str)
            .ok_or_else(|| ToolExecutionError::other("Missing tool image data"))?;
        if image["type"] != "image"
            || image["mediaType"] != "image/png"
            || data.len() > 4_000_000
            || !data.starts_with("iVBORw0KGgo")
        {
            return Err(ToolExecutionError::other("Invalid bounded PNG tool result"));
        }
        content.push(png_block(data.to_owned()));
    }
    Ok(ToolOutput::content(OneOrMany::many(content).map_err(
        |error| ToolExecutionError::other(error.to_string()),
    )?))
}

fn png_block(data: String) -> ToolResultContent {
    ToolResultContent::Image(Image {
        data: DocumentSourceKind::Base64(data),
        media_type: Some(ImageMediaType::PNG),
        ..Default::default()
    })
}

/// Keep the public JSON contract in the existing result stream/history. Native
/// model content is reconstructed explicitly by the same adapter on replay.
/// Transient images (`ai_toolset::transient_media`) are never kept: the JSON
/// says only how many the model was shown.
pub(crate) fn result_json(presentation: &ToolOutput) -> Option<Value> {
    let mut json = presentation
        .as_content()
        .iter()
        .find_map(|part| part.as_json())
        .cloned()
        .or_else(|| {
            presentation
                .as_text()
                .and_then(|text| serde_json::from_str(text).ok())
        })?;
    if showed_transient_images(&json) {
        return Some(json);
    }
    let media: Vec<_> = presentation
        .as_content()
        .iter()
        .filter_map(|part| match part {
            ToolResultContent::Image(Image {
                data: DocumentSourceKind::Base64(data),
                media_type: Some(ImageMediaType::PNG),
                ..
            }) => {
                Some(serde_json::json!({ "type": "image", "mediaType": "image/png", "data": data }))
            }
            _ => None,
        })
        .collect();
    if !media.is_empty() {
        json.as_object_mut()?
            .insert("modelMedia".to_owned(), Value::Array(media));
    }
    Some(json)
}

#[cfg(test)]
mod test;
