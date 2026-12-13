use serde::{Deserialize, Serialize};
use worker::{Date, Method, Request, Response, SqlStorageValue, State};

const MIN_WEIGHT_GRAMS: i64 = 20_000;
const MAX_WEIGHT_GRAMS: i64 = 350_000;

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
struct WeightMeasurement {
    id: String,
    measured_at_ms: i64,
    weight_grams: i64,
}

#[derive(Serialize)]
struct WeightList {
    measurements: Vec<WeightMeasurement>,
}

pub fn handle(state: &State, request: Request) -> worker::Result<Response> {
    let path = request.path();
    match (request.method(), path.as_str()) {
        (Method::Get, "/api/weights") => list(state),
        (Method::Post, "/api/weights") => record(state, &request),
        (Method::Delete, _) => delete(state, path.trim_start_matches("/api/weights/")),
        _ => Response::error("Method not allowed", 405),
    }
}

fn list(state: &State) -> worker::Result<Response> {
    let measurements = state
        .storage()
        .sql()
        .exec(
            r#"SELECT id, measured_at_ms, weight_grams
                FROM weight_measurements
                ORDER BY measured_at_ms DESC, created_at_ms DESC, rowid DESC
                LIMIT 1000"#,
            None,
        )?
        .to_array::<WeightMeasurement>()?;
    Response::from_json(&WeightList { measurements })
}

fn record(state: &State, request: &Request) -> worker::Result<Response> {
    let id = request
        .headers()
        .get("x-weight-id")?
        .map(|value| value.trim().to_ascii_lowercase());
    let Some(id) = id.filter(|value| valid_uuid(value)) else {
        return Response::error("A valid x-weight-id UUID is required", 400);
    };
    let measured_at_ms = integer_header(request, "x-measured-at-ms")?.filter(|value| *value > 0);
    let Some(measured_at_ms) = measured_at_ms else {
        return Response::error("A valid x-measured-at-ms is required", 400);
    };
    let weight_grams = integer_header(request, "x-weight-grams")?
        .filter(|value| (MIN_WEIGHT_GRAMS..=MAX_WEIGHT_GRAMS).contains(value));
    let Some(weight_grams) = weight_grams else {
        return Response::error("Weight must be between 20 and 350 kg", 400);
    };
    let created_at_ms = Date::now().as_millis() as i64;

    state.storage().sql().exec(
        r#"INSERT INTO weight_measurements
            (id, measured_at_ms, weight_grams, note, created_at_ms)
            VALUES (?, ?, ?, '', ?)
            ON CONFLICT(id) DO UPDATE SET measured_at_ms = excluded.measured_at_ms,
                weight_grams = excluded.weight_grams"#,
        Some(vec![
            SqlStorageValue::String(id.clone()),
            SqlStorageValue::Integer(measured_at_ms),
            SqlStorageValue::Integer(weight_grams),
            SqlStorageValue::Integer(created_at_ms),
        ]),
    )?;

    Response::from_json(&WeightMeasurement {
        id,
        measured_at_ms,
        weight_grams,
    })
    .map(|response| response.with_status(201))
}

fn integer_header(request: &Request, name: &str) -> worker::Result<Option<i64>> {
    Ok(request
        .headers()
        .get(name)?
        .and_then(|value| value.trim().parse::<i64>().ok()))
}

fn delete(state: &State, id: &str) -> worker::Result<Response> {
    if !valid_uuid(id) {
        return Response::error("Weight measurement not found", 404);
    }
    let result = state.storage().sql().exec(
        "DELETE FROM weight_measurements WHERE id = ?",
        Some(vec![SqlStorageValue::String(id.to_string())]),
    )?;
    if result.rows_written() == 0 {
        return Response::error("Weight measurement not found", 404);
    }
    Ok(Response::empty()?.with_status(204))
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
    }
}
