use serde::{Deserialize, Serialize};
use worker::{Date, Method, Request, Response, SqlStorageValue as Value, State};

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FoodEntry {
    id: String,
    eaten_at_ms: i64,
    label: String,
    kcal: f64,
    protein: f64,
    carbs: f64,
    fat: f64,
    #[serde(default)]
    note: String,
    #[serde(default)]
    ingredients: Vec<FoodIngredient>,
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FoodIngredient {
    label: String,
    grams: f64,
    kcal: f64,
    protein: f64,
    carbs: f64,
    fat: f64,
    source: String,
}

#[derive(Deserialize)]
struct StoredEntry {
    entry: String,
}

fn valid_id(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

impl FoodEntry {
    fn valid(&self) -> bool {
        valid_id(&self.id)
            && self.eaten_at_ms > 0
            && self.eaten_at_ms <= 253_402_300_799_999
            && !self.label.trim().is_empty()
            && self.label.len() <= 200
            && self.note.len() <= 1000
            && self.ingredients.len() <= 20
            && self.ingredients.iter().all(|i| {
                !i.label.trim().is_empty()
                    && i.label.len() <= 200
                    && i.source.len() <= 1000
                    && i.grams.is_finite()
                    && i.grams > 0.0
                    && i.grams <= 20_000.0
                    && i.kcal.is_finite()
                    && (0.0..=20_000.0).contains(&i.kcal)
                    && [i.protein, i.carbs, i.fat]
                        .iter()
                        .all(|n| n.is_finite() && (0.0..=2_000.0).contains(n))
            })
            && (self.ingredients.is_empty()
                || [
                    (
                        self.kcal,
                        self.ingredients.iter().map(|i| i.kcal).sum::<f64>(),
                    ),
                    (
                        self.protein,
                        self.ingredients.iter().map(|i| i.protein).sum::<f64>(),
                    ),
                    (
                        self.carbs,
                        self.ingredients.iter().map(|i| i.carbs).sum::<f64>(),
                    ),
                    (
                        self.fat,
                        self.ingredients.iter().map(|i| i.fat).sum::<f64>(),
                    ),
                ]
                .iter()
                .all(|(total, sum)| (total - sum).abs() < 0.11))
            && self.kcal.is_finite()
            && (0.0..=20_000.0).contains(&self.kcal)
            && [self.protein, self.carbs, self.fat]
                .iter()
                .all(|n| n.is_finite() && (0.0..=2_000.0).contains(n))
    }
}

pub async fn handle(state: &State, mut request: Request) -> worker::Result<Response> {
    let sql = state.storage().sql();
    match (request.method(), request.path().as_str()) {
        (Method::Get, "/api/food") => {
            let url = request.url()?;
            let param = |key: &str| {
                url.query_pairs()
                    .find(|(k, _)| k == key)
                    .and_then(|(_, v)| v.parse::<i64>().ok())
            };
            let (Some(start), Some(end)) = (param("start"), param("end")) else {
                return Response::error("Provide start and end timestamps", 400);
            };
            if start <= 0 || end <= start || end - start > 32 * 86_400_000 {
                return Response::error("Date range must be between 1 ms and 32 days", 400);
            }
            let entries = sql
                .exec(
                    r#"SELECT json_object('id', id, 'eatenAtMs', eaten_at_ms, 'label', label,
                    'kcal', energy_millicalories / 1000.0, 'protein', protein_mg / 1000.0,
                    'carbs', carbohydrates_mg / 1000.0, 'fat', fat_mg / 1000.0, 'note', note,
                    'ingredients', json(ingredients_json)) AS entry
                    FROM food_log_entries WHERE eaten_at_ms >= ? AND eaten_at_ms < ?
                    ORDER BY eaten_at_ms DESC, id"#,
                    Some(vec![Value::Integer(start), Value::Integer(end)]),
                )?
                .to_array::<StoredEntry>()?
                .into_iter()
                .map(|row| {
                    serde_json::from_str::<FoodEntry>(&row.entry)
                        .map_err(|e| worker::Error::RustError(e.to_string()))
                })
                .collect::<worker::Result<Vec<_>>>()?;
            Response::from_json(&entries)
        }
        (Method::Put, "/api/food") => {
            let Ok(entry) = request.json::<FoodEntry>().await else {
                return Response::error("Invalid food entry", 400);
            };
            let now = Date::now().as_millis() as i64;
            if !entry.valid() {
                return Response::error(
                    "Check the food name, date and non-negative nutrition values",
                    400,
                );
            }
            // A stable client UUID makes retries safe, including after a lost response.
            // Logs snapshot the meal nutrition so later recipe changes cannot alter history.
            sql.exec(
                r#"INSERT INTO food_log_entries
                (id, eaten_at_ms, entry_method, label, portion_milli, energy_millicalories,
                 protein_mg, carbohydrates_mg, fat_mg, note, created_at_ms, updated_at_ms, ingredients_json)
                VALUES (?, ?, 'manual', ?, 1000, ?, ?, ?, ?, ?, ?, ?, ?)
                ON CONFLICT(id) DO NOTHING"#,
                Some(vec![
                    Value::String(entry.id),
                    Value::Integer(entry.eaten_at_ms),
                    Value::String(entry.label.trim().into()),
                    Value::Integer((entry.kcal * 1000.0).round() as i64),
                    Value::Integer((entry.protein * 1000.0).round() as i64),
                    Value::Integer((entry.carbs * 1000.0).round() as i64),
                    Value::Integer((entry.fat * 1000.0).round() as i64),
                    Value::String(entry.note),
                    Value::Integer(now),
                    Value::Integer(now),
                    Value::String(serde_json::to_string(&entry.ingredients)?),
                ]),
            )?;
            Ok(Response::empty()?.with_status(204))
        }
        (Method::Delete, path) if path.starts_with("/api/food/") => {
            let id = path.trim_start_matches("/api/food/");
            if !valid_id(id) {
                return Response::error("Invalid food ID", 400);
            }
            sql.exec(
                "DELETE FROM food_log_entries WHERE id = ?",
                Some(vec![Value::String(id.into())]),
            )?;
            Ok(Response::empty()?.with_status(204))
        }
        _ => Response::error("Method not allowed", 405),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_food_before_storage() {
        let mut entry = FoodEntry {
            id: "019b2db5-9ea7-7000-8000-123456789abc".into(),
            eaten_at_ms: 100,
            label: "Lunch".into(),
            kcal: 500.0,
            protein: 40.0,
            carbs: 50.0,
            fat: 16.0,
            note: String::new(),
            ingredients: vec![],
        };
        assert!(entry.valid());
        entry.protein = -1.0;
        assert!(!entry.valid());
        entry.protein = f64::NAN;
        assert!(!entry.valid());
        entry.protein = 40.0;
        entry.label = " ".into();
        assert!(!entry.valid());
        entry.label = "Lunch".into();
        entry.eaten_at_ms = 90_000_000;
        assert!(
            entry.valid(),
            "Food may be logged on any valid selected day"
        );
        entry.eaten_at_ms = i64::MAX;
        assert!(!entry.valid());
    }
}
