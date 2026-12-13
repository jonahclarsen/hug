use serde::{Deserialize, Serialize};
use worker::{Method, Request, Response, SqlStorageValue, State};

const TEMPLATES: &[(&str, &str)] = &[
    ("upper-a", "30000000-0000-4000-8000-000000000003"),
    ("lower-a", "30000000-0000-4000-8000-000000000004"),
    ("upper-b", "30000000-0000-4000-8000-000000000005"),
    ("lower-b", "30000000-0000-4000-8000-000000000006"),
    ("upper-b-v2", "30000000-0000-4000-8000-000000000007"),
];

// September 17, 2026 UTC; the first scheduled replacement session is September 20.
const ROW_REPLACEMENT_START_MS: i64 = 1789603200000;

const EXERCISES: &[(&str, &str, &str)] = &[
    (
        "goblet-squat",
        "10000000-0000-4000-8000-000000000001",
        "lower-a",
    ),
    (
        "flat-db-bench",
        "10000000-0000-4000-8000-000000000002",
        "upper-a",
    ),
    (
        "one-arm-row",
        "10000000-0000-4000-8000-000000000003",
        "upper-a",
    ),
    ("db-rdl", "10000000-0000-4000-8000-000000000004", "lower-a"),
    (
        "reverse-crunch",
        "10000000-0000-4000-8000-000000000005",
        "lower-a",
    ),
    (
        "bulgarian-split-squat",
        "10000000-0000-4000-8000-000000000006",
        "lower-b",
    ),
    (
        "incline-db-bench",
        "10000000-0000-4000-8000-000000000007",
        "upper-b",
    ),
    (
        "chest-supported-row",
        "10000000-0000-4000-8000-000000000008",
        "upper-b",
    ),
    (
        "seated-db-ohp",
        "10000000-0000-4000-8000-000000000009",
        "upper-b",
    ),
    ("plank", "10000000-0000-4000-8000-000000000010", "lower-b"),
    (
        "incline-db-bench",
        "10000000-0000-4000-8000-000000000007",
        "upper-b-v2",
    ),
    (
        "one-arm-row",
        "10000000-0000-4000-8000-000000000003",
        "upper-b-v2",
    ),
    (
        "seated-db-ohp",
        "10000000-0000-4000-8000-000000000009",
        "upper-b-v2",
    ),
];

#[derive(Deserialize)]
struct SessionRow {
    id: String,
}

#[derive(Deserialize)]
struct CompletedRow {
    exercise_id: String,
    set_number: u32,
    load_grams: u32,
    reps: u32,
    target_load_grams: u32,
    target_reps: u32,
    ready: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CompletedSet {
    exercise_key: &'static str,
    set_number: u32,
    load_grams: u32,
    reps: u32,
    ready: bool,
}

#[derive(Clone, Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Target {
    exercise_key: &'static str,
    load_grams: u32,
    reps: u32,
    note: &'static str,
}

fn initial_target(key: &'static str) -> Target {
    let load_grams = 0;
    Target {
        exercise_key: key,
        load_grams,
        reps: if key == "plank" { 30 } else { 8 },
        note: "",
    }
}

// Progress by completed exposure, never elapsed time.
fn next_target(key: &'static str, sets: &[CompletedRow]) -> Target {
    let Some(first) = sets.first().filter(|set| set.target_reps > 0) else {
        return initial_target(key);
    };
    let mut target = Target {
        exercise_key: key,
        load_grams: first.target_load_grams,
        reps: first.target_reps,
        note: "",
    };
    let rep_limit = match key {
        "reverse-crunch" => 3600,
        "plank" => 60,
        _ => 12,
    };
    // Keep weight and reps paired from an actual set: heaviest load wins,
    // with the highest rep count breaking ties at that load.
    let best = sets.iter().max_by_key(|s| (s.load_grams, s.reps)).unwrap();
    let lighter_load = best.load_grams < target.load_grams;
    let missed_reps = best.load_grams == target.load_grams && best.reps < target.reps;
    target.load_grams = best.load_grams;
    target.reps = best.reps.clamp(1, rep_limit);
    if lighter_load {
        return target;
    }
    if missed_reps
        || sets.len() != 3
        || !sets
            .iter()
            .all(|s| s.ready == 1 && s.reps >= target.reps && s.load_grams == target.load_grams)
    {
        return target;
    }
    if key == "plank" {
        target.reps = (target.reps + target.reps.div_ceil(20)).min(60);
        if target.reps == 60 {
            target.note = "At 60 seconds, use a harder variation rather than longer holds.";
        }
    } else if key == "reverse-crunch" {
        // Bodyweight-only reps continue in pairs; never add an imaginary external load.
        if target.reps <= 3598 {
            target.reps += 2;
        }
    } else if target.reps <= 10 {
        target.reps += 2;
    } else if key == "bulgarian-split-squat" && target.load_grams == 0 {
        target.load_grams = 4000;
        target.reps = 8;
        target.note = "First weighted session: 4 kg in each hand. Edit down if eight controlled reps per side are too hard.";
    } else {
        let next = [
            4000, 6000, 8000, 10000, 11500, 13500, 16000, 18000, 20500, 22500, 24000,
        ]
        .into_iter()
        .find(|load| *load > target.load_grams);
        if let Some(next) = next {
            target.load_grams = next;
            target.reps = 8;
        } else if target.reps >= 12 {
            target.note = "Need more weight";
        }
    }
    target
}

fn targets_for_day(state: &State, template_key: &str, day: i64) -> worker::Result<Vec<Target>> {
    let template_id = TEMPLATES
        .iter()
        .find(|(key, _)| *key == template_key)
        .unwrap()
        .1;
    EXERCISES.iter().filter(|(_, _, t)| *t == template_key).map(|(key, id, _)| {
        let rows = state.storage().sql().exec(
            "SELECT ws.* FROM workout_sets ws WHERE ws.exercise_id = ? AND ws.workout_session_id = (SELECT s2.id FROM workout_sessions s2 JOIN workout_sets w2 ON w2.workout_session_id = s2.id WHERE w2.exercise_id = ? AND s2.started_at_ms < ? AND w2.target_reps > 0 ORDER BY s2.started_at_ms DESC, w2.completed_at_ms DESC, s2.id DESC LIMIT 1) ORDER BY ws.set_number",
            Some(vec![SqlStorageValue::String(id.to_string()), SqlStorageValue::String(id.to_string()), SqlStorageValue::Integer(day)]),
        )?.to_array::<CompletedRow>()?;
        // Once a day has started, retain its prescription even if a past day is edited.
        let today = state.storage().sql().exec(
            "SELECT ws.* FROM workout_sets ws JOIN workout_sessions s ON s.id = ws.workout_session_id WHERE ws.exercise_id = ? AND s.started_at_ms = ? AND s.workout_template_version_id = ? AND ws.target_reps > 0 ORDER BY ws.set_number LIMIT 1",
            Some(vec![SqlStorageValue::String(id.to_string()), SqlStorageValue::Integer(day), SqlStorageValue::String(template_id.to_string())]),
        )?.to_array::<CompletedRow>()?;
        Ok(if let Some(saved) = today.first() {
            Target { exercise_key: key, load_grams: saved.target_load_grams, reps: saved.target_reps, note: "" }
        } else { next_target(key, &rows) })
    }).collect()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WorkoutDay {
    session_id: Option<String>,
    completed: Vec<CompletedSet>,
    targets: Vec<Target>,
}

pub fn handle(state: &State, request: Request) -> worker::Result<Response> {
    match (request.method(), request.path().as_str()) {
        (Method::Get, "/api/workouts/today") => get_day(state, &request),
        (Method::Post, "/api/workouts/sets") => complete_set(state, &request),
        (Method::Delete, "/api/workouts/sets") => uncomplete_set(state, &request),
        (Method::Post, "/api/workouts/readiness") => readiness(state, &request),
        _ => Response::error("Not found", 404),
    }
}

fn get_day(state: &State, request: &Request) -> worker::Result<Response> {
    let Some((template_key, template_id, day_start_ms)) = request_context(request)? else {
        return Response::error("Valid workout and day headers are required", 400);
    };
    let targets = targets_for_day(state, template_key, day_start_ms)?;
    let sessions = state
        .storage()
        .sql()
        .exec(
            "SELECT id FROM workout_sessions WHERE workout_template_version_id = ? AND started_at_ms = ?",
            Some(vec![
                SqlStorageValue::String(template_id.to_string()),
                SqlStorageValue::Integer(day_start_ms),
            ]),
        )?
        .to_array::<SessionRow>()?;
    let Some(session) = sessions.into_iter().next() else {
        return Response::from_json(&WorkoutDay {
            session_id: None,
            completed: Vec::new(),
            targets,
        });
    };
    let completed = state
        .storage()
        .sql()
        .exec(
            "SELECT * FROM workout_sets WHERE workout_session_id = ? ORDER BY completed_at_ms",
            Some(vec![SqlStorageValue::String(session.id.clone())]),
        )?
        .to_array::<CompletedRow>()?
        .into_iter()
        .filter_map(|row| {
            exercise_key_for_id(&row.exercise_id, template_key).map(|exercise_key| CompletedSet {
                exercise_key,
                set_number: row.set_number,
                load_grams: row.load_grams,
                reps: row.reps,
                ready: row.ready == 1,
            })
        })
        .collect();
    Response::from_json(&WorkoutDay {
        session_id: Some(session.id),
        completed,
        targets,
    })
}

fn complete_set(state: &State, request: &Request) -> worker::Result<Response> {
    let Some((template_key, template_id, day_start_ms)) = request_context(request)? else {
        return Response::error("Valid workout and day headers are required", 400);
    };
    let Some(session_id) = uuid_header(request, "x-session-id")? else {
        return Response::error("A valid session UUID is required", 400);
    };
    let Some(set_id) = uuid_header(request, "x-set-id")? else {
        return Response::error("A valid set UUID is required", 400);
    };
    let Some((_, exercise_id, _)) = exercise_from_request(request, template_key)? else {
        return Response::error("That exercise is not part of this workout", 400);
    };
    let Some(set_number) = set_number(request)? else {
        return Response::error("Set number must be between 1 and 3", 400);
    };
    let Some(completed_at_ms) = positive_integer_header(request, "x-completed-at-ms")? else {
        return Response::error("A valid completion time is required", 400);
    };
    let Some(load) = integer_header(request, "x-load-grams", 0, 200000)? else {
        return Response::error("Load must be 0–200000 grams", 400);
    };
    let Some(reps) = integer_header(request, "x-reps", 1, 3600)? else {
        return Response::error("Reps or seconds must be 1–3600", 400);
    };
    let target = targets_for_day(state, template_key, day_start_ms)?
        .into_iter()
        .find(|t| {
            EXERCISES
                .iter()
                .any(|(key, id, _)| *id == exercise_id && *key == t.exercise_key)
        })
        .ok_or_else(|| worker::Error::RustError("Missing exercise target".into()))?;

    state.storage().sql().exec(
        "INSERT OR IGNORE INTO workout_sessions (id, workout_template_version_id, started_at_ms, note) VALUES (?, ?, ?, '')",
        Some(vec![
            SqlStorageValue::String(session_id),
            SqlStorageValue::String(template_id.to_string()),
            SqlStorageValue::Integer(day_start_ms),
        ]),
    )?;
    let actual_session = state
        .storage()
        .sql()
        .exec(
            "SELECT id FROM workout_sessions WHERE workout_template_version_id = ? AND started_at_ms = ?",
            Some(vec![
                SqlStorageValue::String(template_id.to_string()),
                SqlStorageValue::Integer(day_start_ms),
            ]),
        )?
        .one::<SessionRow>()?;
    let actual_session_id = actual_session.id;
    state.storage().sql().exec(
        r#"INSERT INTO workout_sets
            (id, workout_session_id, exercise_id, set_number, load_grams, reps, completed_at_ms, target_load_grams, target_reps, ready)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 1)
            ON CONFLICT(workout_session_id, exercise_id, set_number) DO UPDATE SET
            load_grams = excluded.load_grams, reps = excluded.reps,
            target_load_grams = CASE WHEN workout_sets.target_reps = 0 THEN excluded.target_load_grams ELSE workout_sets.target_load_grams END,
            target_reps = CASE WHEN workout_sets.target_reps = 0 THEN excluded.target_reps ELSE workout_sets.target_reps END,
            ready = CASE WHEN workout_sets.load_grams = excluded.load_grams AND workout_sets.reps = excluded.reps THEN workout_sets.ready ELSE 0 END"#,
        Some(vec![
            SqlStorageValue::String(set_id),
            SqlStorageValue::String(actual_session_id.clone()),
            SqlStorageValue::String(exercise_id.to_string()),
            SqlStorageValue::Integer(i64::from(set_number)),
            SqlStorageValue::Integer(load),
            SqlStorageValue::Integer(reps),
            SqlStorageValue::Integer(completed_at_ms),
            SqlStorageValue::Integer(i64::from(target.load_grams)),
            SqlStorageValue::Integer(i64::from(target.reps)),
        ]),
    )?;
    state.storage().sql().exec(
        r#"INSERT OR IGNORE INTO workout_session_completions
            (workout_session_id, completed_at_ms)
            SELECT ?, ? WHERE (
                SELECT COUNT(*) FROM workout_sets WHERE workout_session_id = ?
            ) >= ?"#,
        Some(vec![
            SqlStorageValue::String(actual_session_id.clone()),
            SqlStorageValue::Integer(completed_at_ms),
            SqlStorageValue::String(actual_session_id),
            SqlStorageValue::Integer(
                (EXERCISES
                    .iter()
                    .filter(|(_, _, key)| *key == template_key)
                    .count()
                    * 3) as i64,
            ),
        ]),
    )?;
    Ok(Response::empty()?.with_status(201))
}

fn integer_header(
    request: &Request,
    name: &str,
    min: i64,
    max: i64,
) -> worker::Result<Option<i64>> {
    Ok(request
        .headers()
        .get(name)?
        .and_then(|v| v.parse::<i64>().ok())
        .filter(|v| (min..=max).contains(v)))
}

fn readiness(state: &State, request: &Request) -> worker::Result<Response> {
    let Some((key, template, day)) = request_context(request)? else {
        return Response::error("Invalid day", 400);
    };
    let Some((_, exercise, _)) = exercise_from_request(request, key)? else {
        return Response::error("Invalid exercise", 400);
    };
    let Some(ready) = integer_header(request, "x-ready", 0, 1)? else {
        return Response::error("Invalid readiness", 400);
    };
    state.storage().sql().exec(
        "UPDATE workout_sets SET ready = ? WHERE exercise_id = ? AND workout_session_id IN (SELECT id FROM workout_sessions WHERE workout_template_version_id = ? AND started_at_ms = ?) AND (SELECT COUNT(*) FROM workout_sets w WHERE w.workout_session_id = workout_sets.workout_session_id AND w.exercise_id = workout_sets.exercise_id) = 3",
        Some(vec![SqlStorageValue::Integer(ready), SqlStorageValue::String(exercise.into()), SqlStorageValue::String(template.into()), SqlStorageValue::Integer(day)]),
    )?;
    Response::empty()
}

fn uncomplete_set(state: &State, request: &Request) -> worker::Result<Response> {
    let Some((template_key, template_id, day_start_ms)) = request_context(request)? else {
        return Response::error("Valid workout and day headers are required", 400);
    };
    let Some((_, exercise_id, _)) = exercise_from_request(request, template_key)? else {
        return Response::error("That exercise is not part of this workout", 400);
    };
    let Some(set_number) = set_number(request)? else {
        return Response::error("Set number must be between 1 and 3", 400);
    };
    state.storage().sql().exec(
        r#"DELETE FROM workout_sets
            WHERE exercise_id = ? AND set_number = ? AND workout_session_id IN (
                SELECT id FROM workout_sessions
                WHERE workout_template_version_id = ? AND started_at_ms = ?
            )"#,
        Some(vec![
            SqlStorageValue::String(exercise_id.to_string()),
            SqlStorageValue::Integer(i64::from(set_number)),
            SqlStorageValue::String(template_id.to_string()),
            SqlStorageValue::Integer(day_start_ms),
        ]),
    )?;
    state.storage().sql().exec(
        r#"DELETE FROM workout_session_completions
            WHERE workout_session_id IN (
                SELECT id FROM workout_sessions
                WHERE workout_template_version_id = ? AND started_at_ms = ?
            )"#,
        Some(vec![
            SqlStorageValue::String(template_id.to_string()),
            SqlStorageValue::Integer(day_start_ms),
        ]),
    )?;
    state.storage().sql().exec(
        r#"DELETE FROM workout_sessions
            WHERE workout_template_version_id = ? AND started_at_ms = ?
              AND NOT EXISTS (
                SELECT 1 FROM workout_sets WHERE workout_session_id = workout_sessions.id
              )"#,
        Some(vec![
            SqlStorageValue::String(template_id.to_string()),
            SqlStorageValue::Integer(day_start_ms),
        ]),
    )?;
    Ok(Response::empty()?.with_status(204))
}

fn request_context(request: &Request) -> worker::Result<Option<(&str, &str, i64)>> {
    let template_key = request
        .headers()
        .get("x-workout-key")?
        .map(|value| value.to_ascii_lowercase());
    let Some(template_key) = template_key else {
        return Ok(None);
    };
    let Some(&(template_key, template_id)) = TEMPLATES
        .iter()
        .find(|(key, _)| *key == template_key && *key != "upper-b-v2")
    else {
        return Ok(None);
    };
    let Some(day_start_ms) = positive_integer_header(request, "x-day-start-ms")? else {
        return Ok(None);
    };
    if template_key == "upper-b" && day_start_ms >= ROW_REPLACEMENT_START_MS {
        return Ok(Some((
            "upper-b-v2",
            "30000000-0000-4000-8000-000000000007",
            day_start_ms,
        )));
    }
    Ok(Some((template_key, template_id, day_start_ms)))
}

fn exercise_from_request(
    request: &Request,
    template_key: &str,
) -> worker::Result<Option<(&'static str, &'static str, &'static str)>> {
    let exercise_key = request.headers().get("x-exercise-key")?;
    Ok(exercise_key.and_then(|key| {
        EXERCISES
            .iter()
            .copied()
            .find(|(slug, _, workout)| *slug == key && *workout == template_key)
    }))
}

fn exercise_key_for_id(id: &str, template_key: &str) -> Option<&'static str> {
    EXERCISES
        .iter()
        .find(|(_, exercise_id, workout)| *exercise_id == id && *workout == template_key)
        .map(|(slug, _, _)| *slug)
}

fn set_number(request: &Request) -> worker::Result<Option<u32>> {
    Ok(positive_integer_header(request, "x-set-number")?
        .and_then(|value| u32::try_from(value).ok())
        .filter(|value| (1..=3).contains(value)))
}

fn positive_integer_header(request: &Request, name: &str) -> worker::Result<Option<i64>> {
    Ok(request
        .headers()
        .get(name)?
        .and_then(|value| value.trim().parse::<i64>().ok())
        .filter(|value| *value > 0))
}

fn uuid_header(request: &Request, name: &str) -> worker::Result<Option<String>> {
    Ok(request
        .headers()
        .get(name)?
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| valid_uuid(value)))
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

    fn completed(load: u32, reps: u32) -> Vec<CompletedRow> {
        (1..=3)
            .map(|number| CompletedRow {
                exercise_id: String::new(),
                set_number: number,
                load_grams: load,
                reps,
                target_load_grams: load,
                target_reps: reps,
                ready: 1,
            })
            .collect()
    }

    #[test]
    fn every_rep_exercise_advances_by_two() {
        for (key, _, _) in EXERCISES.iter().filter(|(key, _, _)| *key != "plank") {
            for reps in [8, 9, 10] {
                let next = next_target(key, &completed(13500, reps));
                assert_eq!(next.reps, reps + 2, "{key}");
                assert_eq!(next.load_grams, 13500, "{key}");
            }
        }
        assert_eq!(next_target("reverse-crunch", &completed(0, 12)).reps, 14);
        assert_eq!(next_target("reverse-crunch", &completed(0, 13)).reps, 15);
    }

    #[test]
    fn every_weighted_exercise_continues_past_sixteen() {
        for (key, _, _) in EXERCISES
            .iter()
            .filter(|(key, _, _)| !matches!(*key, "plank" | "reverse-crunch"))
        {
            for (load, next_load) in [
                (4000, 6000),
                (6000, 8000),
                (8000, 10000),
                (10000, 11500),
                (11500, 13500),
                (13500, 16000),
                (16000, 18000),
                (18000, 20500),
                (20000, 20500),
                (20500, 22500),
                (22500, 24000),
            ] {
                for reps in [11, 12] {
                    let next = next_target(key, &completed(load, reps));
                    assert_eq!(next.load_grams, next_load, "{key} at {load}");
                    assert_eq!(next.reps, 8, "{key}");
                    assert!(next.note.is_empty());
                }
            }
        }
        let next = next_target("bulgarian-split-squat", &completed(0, 12));
        assert_eq!((next.load_grams, next.reps), (4000, 8));
    }

    #[test]
    fn equipment_limit_keeps_target_and_notifies_only_at_twelve() {
        let at_max = next_target("one-arm-row", &completed(24000, 12));
        assert_eq!((at_max.load_grams, at_max.reps), (24000, 12));
        assert_eq!(at_max.note, "Need more weight");
        let odd = next_target("one-arm-row", &completed(24000, 11));
        assert_eq!((odd.load_grams, odd.reps), (24000, 11));
        assert!(odd.note.is_empty());
        let mut not_ready = completed(24000, 12);
        not_ready[0].ready = 0;
        assert!(next_target("one-arm-row", &not_ready).note.is_empty());
    }

    #[test]
    fn progression_still_requires_three_ready_sets() {
        let mut sets = completed(13500, 10);
        sets[0].ready = 0;
        assert_eq!(next_target("seated-db-ohp", &sets).reps, 10);
        sets[0].ready = 1;
        sets.pop();
        assert_eq!(next_target("seated-db-ohp", &sets).reps, 10);
    }

    #[test]
    fn exercise_ids_are_unique_within_templates_and_assigned() {
        let ids = EXERCISES
            .iter()
            .map(|(_, id, workout)| (*id, *workout))
            .collect::<std::collections::HashSet<_>>();
        assert_eq!(ids.len(), EXERCISES.len());
        assert!(
            EXERCISES
                .iter()
                .all(|(_, _, workout)| TEMPLATES.iter().any(|(key, _)| key == workout))
        );
    }
}
