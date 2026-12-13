use serde::{Deserialize, Serialize};
use worker::{Method, Request, Response, SqlStorageValue, State};

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Weight {
    timestamp: i64,
    grams: i64,
}
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Lift {
    timestamp: i64,
    exercise: String,
    name: String,
    volume: f64,
    load: f64,
}
#[derive(Deserialize, Serialize)]
struct Calories {
    timestamp: i64,
    kcal: f64,
}
#[derive(Serialize)]
struct Progress {
    weights: Vec<Weight>,
    lifts: Vec<Lift>,
    calories: Vec<Calories>,
}

pub fn handle(state: &State, request: Request) -> worker::Result<Response> {
    if request.method() != Method::Get {
        return Response::error("Method not allowed", 405);
    }
    let url = request.url()?;
    let param = |name: &str| {
        url.query_pairs()
            .find(|(key, _)| key == name)
            .and_then(|(_, value)| value.parse::<i64>().ok())
    };
    let (Some(start), Some(end)) = (param("start"), param("end")) else {
        return Response::error("Provide start and end timestamps", 400);
    };
    if start <= 0
        || end <= start
        || end
            .checked_sub(start)
            .is_none_or(|span| span > 367 * 86_400_000)
    {
        return Response::error("Invalid date range (maximum one year)", 400);
    }
    let args = || {
        Some(vec![
            SqlStorageValue::Integer(start),
            SqlStorageValue::Integer(end),
        ])
    };
    let sql = state.storage().sql();
    let weights=sql.exec("SELECT measured_at_ms AS timestamp, weight_grams AS grams FROM weight_measurements WHERE measured_at_ms>=? AND measured_at_ms<? ORDER BY measured_at_ms,created_at_ms,rowid",args())?.to_array::<Weight>()?;
    let lifts=sql.exec("SELECT sessions.started_at_ms AS timestamp, exercises.id AS exercise, exercises.name AS name, SUM(sets.load_grams * sets.reps)/1000.0 AS volume, MAX(sets.load_grams)/1000.0 AS load FROM workout_sets sets JOIN workout_sessions sessions ON sessions.id=sets.workout_session_id JOIN exercises ON exercises.id=sets.exercise_id WHERE sessions.started_at_ms>=? AND sessions.started_at_ms<? AND sets.reps>0 AND sets.load_grams>0 AND exercises.id!='10000000-0000-4000-8000-000000000010' GROUP BY sessions.started_at_ms,exercises.id ORDER BY sessions.started_at_ms,exercises.id",args())?.to_array::<Lift>()?;
    let calories=sql.exec("SELECT eaten_at_ms AS timestamp,SUM(energy_millicalories)/1000.0 AS kcal FROM food_log_entries WHERE eaten_at_ms>=? AND eaten_at_ms<? GROUP BY eaten_at_ms ORDER BY eaten_at_ms",args())?.to_array::<Calories>()?;
    let mut response = Response::from_json(&Progress {
        weights,
        lifts,
        calories,
    })?;
    response.headers_mut().set("Cache-Control", "no-store")?;
    Ok(response)
}
