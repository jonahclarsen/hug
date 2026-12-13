use serde::{Deserialize, Serialize};
use worker::{Date, Headers, Method, Request, Response, SqlStorageValue, State};

const MAX_PHOTO_BYTES: usize = 1_500_000;
const MAX_PHOTO_EDGE: u32 = 2_048;

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
struct PhotoMetadata {
    id: String,
    captured_at_ms: i64,
    uploaded_at_ms: i64,
    width_px: u32,
    height_px: u32,
    byte_length: u32,
}

#[derive(Serialize)]
struct PhotoList {
    photos: Vec<PhotoMetadata>,
}

pub async fn handle(state: &State, mut request: Request) -> worker::Result<Response> {
    let path = request.path();
    match (request.method(), path.as_str()) {
        (Method::Get, "/api/photos") => list(state),
        (Method::Post, "/api/photos") => upload(state, &mut request).await,
        (Method::Get, _) => {
            let id = path.trim_start_matches("/api/photos/");
            image(state, id)
        }
        (Method::Delete, _) => {
            let id = path.trim_start_matches("/api/photos/");
            delete(state, id)
        }
        _ => Response::error("Method not allowed", 405),
    }
}

fn list(state: &State) -> worker::Result<Response> {
    let photos = state
        .storage()
        .sql()
        .exec(
            r#"SELECT id, captured_at_ms, uploaded_at_ms, width_px, height_px, byte_length
                FROM progress_photos
                ORDER BY captured_at_ms DESC
                LIMIT 1000"#,
            None,
        )?
        .to_array::<PhotoMetadata>()?;
    Response::from_json(&PhotoList { photos })
}

async fn upload(state: &State, request: &mut Request) -> worker::Result<Response> {
    let mime_type = request.headers().get("content-type")?.unwrap_or_default();
    if mime_type != "image/jpeg" {
        return Response::error("Photos must be JPEG images", 415);
    }

    let id = match required_header(request, "x-photo-id")? {
        Some(value) if valid_uuid(&value) => value,
        _ => return Response::error("A valid x-photo-id UUID is required", 400),
    };
    let captured_at_ms = match positive_i64_header(request, "x-captured-at-ms")? {
        Some(value) => value,
        None => return Response::error("A valid x-captured-at-ms is required", 400),
    };
    let width_px = match bounded_dimension_header(request, "x-photo-width")? {
        Some(value) => value,
        None => return Response::error("x-photo-width must be between 1 and 2048", 400),
    };
    let height_px = match bounded_dimension_header(request, "x-photo-height")? {
        Some(value) => value,
        None => return Response::error("x-photo-height must be between 1 and 2048", 400),
    };

    if request
        .headers()
        .get("content-length")?
        .and_then(|value| value.parse::<usize>().ok())
        .is_some_and(|length| length > MAX_PHOTO_BYTES)
    {
        return Response::error("Photo exceeds the 1.5 MB limit", 413);
    }

    let bytes = request.bytes().await?;
    if !(100..=MAX_PHOTO_BYTES).contains(&bytes.len()) {
        return Response::error("Photo must be between 100 bytes and 1.5 MB", 413);
    }
    if !bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        return Response::error("Photo body is not a valid JPEG", 415);
    }

    let uploaded_at_ms = Date::now().as_millis() as i64;
    let byte_length = bytes.len() as u32;
    state.storage().sql().exec(
        r#"INSERT INTO progress_photos
            (id, captured_at_ms, uploaded_at_ms, width_px, height_px, mime_type, byte_length, image_data)
            VALUES (?, ?, ?, ?, ?, 'image/jpeg', ?, ?)"#,
        Some(vec![
            SqlStorageValue::String(id.clone()),
            SqlStorageValue::Integer(captured_at_ms),
            SqlStorageValue::Integer(uploaded_at_ms),
            SqlStorageValue::Integer(i64::from(width_px)),
            SqlStorageValue::Integer(i64::from(height_px)),
            SqlStorageValue::Integer(i64::from(byte_length)),
            SqlStorageValue::Blob(bytes),
        ]),
    )?;

    Response::from_json(&PhotoMetadata {
        id,
        captured_at_ms,
        uploaded_at_ms,
        width_px,
        height_px,
        byte_length,
    })
    .map(|response| response.with_status(201))
}

fn image(state: &State, id: &str) -> worker::Result<Response> {
    if !valid_uuid(id) {
        return Response::error("Photo not found", 404);
    }
    let mut rows = state
        .storage()
        .sql()
        .exec(
            "SELECT mime_type, image_data FROM progress_photos WHERE id = ?",
            Some(vec![SqlStorageValue::String(id.to_string())]),
        )?
        .raw();
    let Some(row) = rows.next().transpose()? else {
        return Response::error("Photo not found", 404);
    };
    let [
        SqlStorageValue::String(mime_type),
        SqlStorageValue::Blob(bytes),
    ] = row.as_slice()
    else {
        return Response::error("Stored photo is invalid", 500);
    };

    let headers = Headers::new();
    headers.set("Content-Type", mime_type)?;
    headers.set("Cache-Control", "private, max-age=31536000, immutable")?;
    headers.set("X-Content-Type-Options", "nosniff")?;
    Ok(Response::from_bytes(bytes.clone())?.with_headers(headers))
}

fn delete(state: &State, id: &str) -> worker::Result<Response> {
    if !valid_uuid(id) {
        return Response::error("Photo not found", 404);
    }
    let result = state.storage().sql().exec(
        "DELETE FROM progress_photos WHERE id = ?",
        Some(vec![SqlStorageValue::String(id.to_string())]),
    )?;
    if result.rows_written() == 0 {
        return Response::error("Photo not found", 404);
    }
    Ok(Response::empty()?.with_status(204))
}

fn required_header(request: &Request, name: &str) -> worker::Result<Option<String>> {
    Ok(request
        .headers()
        .get(name)?
        .map(|value| value.trim().to_ascii_lowercase()))
}

fn positive_i64_header(request: &Request, name: &str) -> worker::Result<Option<i64>> {
    Ok(required_header(request, name)?
        .and_then(|value| value.parse::<i64>().ok())
        .filter(|value| *value > 0))
}

fn bounded_dimension_header(request: &Request, name: &str) -> worker::Result<Option<u32>> {
    Ok(required_header(request, name)?
        .and_then(|value| value.parse::<u32>().ok())
        .filter(|value| (1..=MAX_PHOTO_EDGE).contains(value)))
}

fn valid_uuid(value: &str) -> bool {
    value.len() == 36
        && value.bytes().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_lowercase_uuid_shape() {
        assert!(valid_uuid("019b2db5-9ea7-7000-8000-123456789abc"));
        assert!(!valid_uuid("019B2DB5-9EA7-7000-8000-123456789ABC"));
        assert!(!valid_uuid("../not-a-photo"));
    }
}
