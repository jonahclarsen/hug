use std::collections::HashSet;

use serde::Deserialize;
use worker::{Date, SqlStorageValue, State};

struct Migration {
    version: i32,
    name: &'static str,
    statements: &'static [&'static str],
}

#[derive(Deserialize)]
struct AppliedMigration {
    version: i32,
}

const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "system",
        statements: &[r#"CREATE TABLE app_settings (
                singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
                timezone TEXT NOT NULL CHECK (length(timezone) > 0),
                weight_unit TEXT NOT NULL CHECK (weight_unit IN ('kg', 'lb')),
                created_at_ms INTEGER NOT NULL CHECK (created_at_ms > 0),
                updated_at_ms INTEGER NOT NULL CHECK (updated_at_ms >= created_at_ms)
            ) STRICT"#],
    },
    Migration {
        version: 2,
        name: "food_and_open_food_facts",
        statements: &[
            r#"CREATE TABLE open_food_facts_products (
                code TEXT PRIMARY KEY CHECK (length(code) BETWEEN 4 AND 40 AND code NOT GLOB '*[^0-9]*'),
                product_name TEXT NOT NULL DEFAULT '',
                generic_name TEXT NOT NULL DEFAULT '',
                brands TEXT NOT NULL DEFAULT '',
                quantity TEXT NOT NULL DEFAULT '',
                serving_size TEXT NOT NULL DEFAULT '',
                ingredients_text TEXT NOT NULL DEFAULT '',
                ingredients_language TEXT NOT NULL DEFAULT '',
                nutrition_data_per TEXT NOT NULL DEFAULT 'unknown'
                    CHECK (nutrition_data_per IN ('100g', 'serving', 'unknown')),
                image_front_small_url TEXT NOT NULL DEFAULT '',
                source_schema_version INTEGER NOT NULL DEFAULT 0 CHECK (source_schema_version >= 0),
                source_modified_at_s INTEGER NOT NULL DEFAULT 0 CHECK (source_modified_at_s >= 0),
                fetched_at_ms INTEGER NOT NULL CHECK (fetched_at_ms > 0)
            ) STRICT"#,
            r#"CREATE TABLE open_food_facts_nutrients (
                product_code TEXT NOT NULL REFERENCES open_food_facts_products(code) ON DELETE CASCADE,
                nutrient_id TEXT NOT NULL CHECK (length(nutrient_id) > 0),
                basis TEXT NOT NULL CHECK (basis IN ('100g', 'serving')),
                value_microunits INTEGER NOT NULL CHECK (value_microunits >= 0),
                unit TEXT NOT NULL CHECK (length(unit) > 0),
                PRIMARY KEY (product_code, nutrient_id, basis)
            ) STRICT"#,
            r#"CREATE TABLE open_food_facts_product_tags (
                product_code TEXT NOT NULL REFERENCES open_food_facts_products(code) ON DELETE CASCADE,
                tag_type TEXT NOT NULL CHECK (tag_type IN ('category', 'label', 'allergen')),
                tag TEXT NOT NULL CHECK (length(tag) > 0),
                PRIMARY KEY (product_code, tag_type, tag)
            ) STRICT"#,
            r#"CREATE TABLE open_food_facts_ingredients (
                product_code TEXT NOT NULL REFERENCES open_food_facts_products(code) ON DELETE CASCADE,
                position INTEGER NOT NULL CHECK (position >= 0),
                ingredient_id TEXT NOT NULL DEFAULT '',
                ingredient_text TEXT NOT NULL DEFAULT '',
                vegan_status TEXT NOT NULL DEFAULT 'unknown',
                vegetarian_status TEXT NOT NULL DEFAULT 'unknown',
                PRIMARY KEY (product_code, position),
                CHECK (length(ingredient_id) > 0 OR length(ingredient_text) > 0)
            ) STRICT"#,
            r#"CREATE TABLE open_food_facts_ingredient_percentages (
                product_code TEXT NOT NULL,
                position INTEGER NOT NULL,
                percent_milli INTEGER NOT NULL CHECK (percent_milli BETWEEN 0 AND 100000),
                PRIMARY KEY (product_code, position),
                FOREIGN KEY (product_code, position)
                    REFERENCES open_food_facts_ingredients(product_code, position) ON DELETE CASCADE
            ) STRICT"#,
            r#"CREATE TABLE food_items (
                id TEXT PRIMARY KEY CHECK (length(id) = 36),
                name TEXT NOT NULL CHECK (length(name) > 0),
                serving_quantity_milli INTEGER NOT NULL CHECK (serving_quantity_milli > 0),
                serving_unit TEXT NOT NULL CHECK (serving_unit IN ('g', 'ml', 'item', 'serving')),
                energy_millicalories INTEGER NOT NULL CHECK (energy_millicalories >= 0),
                protein_mg INTEGER NOT NULL CHECK (protein_mg >= 0),
                carbohydrates_mg INTEGER NOT NULL CHECK (carbohydrates_mg >= 0),
                fat_mg INTEGER NOT NULL CHECK (fat_mg >= 0),
                active INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1)),
                created_at_ms INTEGER NOT NULL CHECK (created_at_ms > 0),
                updated_at_ms INTEGER NOT NULL CHECK (updated_at_ms >= created_at_ms)
            ) STRICT"#,
            r#"CREATE TABLE food_item_open_food_facts (
                food_item_id TEXT PRIMARY KEY REFERENCES food_items(id) ON DELETE CASCADE,
                product_code TEXT NOT NULL REFERENCES open_food_facts_products(code),
                UNIQUE (product_code)
            ) STRICT"#,
            r#"CREATE TABLE meal_presets (
                id TEXT PRIMARY KEY CHECK (length(id) = 36),
                name TEXT NOT NULL CHECK (length(name) > 0),
                active INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1)),
                created_at_ms INTEGER NOT NULL CHECK (created_at_ms > 0)
            ) STRICT"#,
            r#"CREATE TABLE meal_preset_versions (
                id TEXT PRIMARY KEY CHECK (length(id) = 36),
                meal_preset_id TEXT NOT NULL REFERENCES meal_presets(id) ON DELETE CASCADE,
                version INTEGER NOT NULL CHECK (version > 0),
                energy_millicalories INTEGER NOT NULL CHECK (energy_millicalories >= 0),
                protein_mg INTEGER NOT NULL CHECK (protein_mg >= 0),
                carbohydrates_mg INTEGER NOT NULL CHECK (carbohydrates_mg >= 0),
                fat_mg INTEGER NOT NULL CHECK (fat_mg >= 0),
                created_at_ms INTEGER NOT NULL CHECK (created_at_ms > 0),
                UNIQUE (meal_preset_id, version)
            ) STRICT"#,
            r#"CREATE TABLE meal_preset_ingredients (
                meal_preset_version_id TEXT NOT NULL REFERENCES meal_preset_versions(id) ON DELETE CASCADE,
                position INTEGER NOT NULL CHECK (position >= 0),
                food_item_id TEXT NOT NULL REFERENCES food_items(id),
                quantity_milli INTEGER NOT NULL CHECK (quantity_milli > 0),
                unit TEXT NOT NULL CHECK (unit IN ('g', 'ml', 'item', 'serving')),
                PRIMARY KEY (meal_preset_version_id, position)
            ) STRICT"#,
            r#"CREATE TABLE food_log_entries (
                id TEXT PRIMARY KEY CHECK (length(id) = 36),
                eaten_at_ms INTEGER NOT NULL CHECK (eaten_at_ms > 0),
                entry_method TEXT NOT NULL CHECK (entry_method IN ('preset', 'manual', 'ai')),
                label TEXT NOT NULL CHECK (length(label) > 0),
                portion_milli INTEGER NOT NULL CHECK (portion_milli > 0),
                energy_millicalories INTEGER NOT NULL CHECK (energy_millicalories >= 0),
                protein_mg INTEGER NOT NULL CHECK (protein_mg >= 0),
                carbohydrates_mg INTEGER NOT NULL CHECK (carbohydrates_mg >= 0),
                fat_mg INTEGER NOT NULL CHECK (fat_mg >= 0),
                note TEXT NOT NULL DEFAULT '',
                created_at_ms INTEGER NOT NULL CHECK (created_at_ms > 0),
                updated_at_ms INTEGER NOT NULL CHECK (updated_at_ms >= created_at_ms)
            ) STRICT"#,
            r#"CREATE TABLE food_log_preset_origins (
                food_log_entry_id TEXT PRIMARY KEY REFERENCES food_log_entries(id) ON DELETE CASCADE,
                meal_preset_version_id TEXT NOT NULL REFERENCES meal_preset_versions(id)
            ) STRICT"#,
            r#"CREATE TABLE food_log_ai_estimates (
                food_log_entry_id TEXT PRIMARY KEY REFERENCES food_log_entries(id) ON DELETE CASCADE,
                original_description TEXT NOT NULL CHECK (length(original_description) > 0),
                low_energy_millicalories INTEGER NOT NULL CHECK (low_energy_millicalories >= 0),
                high_energy_millicalories INTEGER NOT NULL
                    CHECK (high_energy_millicalories >= low_energy_millicalories),
                low_protein_mg INTEGER NOT NULL CHECK (low_protein_mg >= 0),
                high_protein_mg INTEGER NOT NULL CHECK (high_protein_mg >= low_protein_mg)
            ) STRICT"#,
            r#"CREATE INDEX food_log_entries_eaten_at_idx ON food_log_entries(eaten_at_ms)"#,
            r#"CREATE INDEX meal_preset_versions_preset_idx
                ON meal_preset_versions(meal_preset_id, version DESC)"#,
        ],
    },
    Migration {
        version: 3,
        name: "workouts",
        statements: &[
            r#"CREATE TABLE exercises (
                id TEXT PRIMARY KEY CHECK (length(id) = 36),
                name TEXT NOT NULL UNIQUE CHECK (length(name) > 0),
                instructions TEXT NOT NULL DEFAULT '',
                active INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1)),
                created_at_ms INTEGER NOT NULL CHECK (created_at_ms > 0)
            ) STRICT"#,
            r#"CREATE TABLE workout_templates (
                id TEXT PRIMARY KEY CHECK (length(id) = 36),
                name TEXT NOT NULL UNIQUE CHECK (length(name) > 0),
                active INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1)),
                created_at_ms INTEGER NOT NULL CHECK (created_at_ms > 0)
            ) STRICT"#,
            r#"CREATE TABLE workout_template_versions (
                id TEXT PRIMARY KEY CHECK (length(id) = 36),
                workout_template_id TEXT NOT NULL REFERENCES workout_templates(id) ON DELETE CASCADE,
                version INTEGER NOT NULL CHECK (version > 0),
                created_at_ms INTEGER NOT NULL CHECK (created_at_ms > 0),
                UNIQUE (workout_template_id, version)
            ) STRICT"#,
            r#"CREATE TABLE workout_template_exercises (
                workout_template_version_id TEXT NOT NULL
                    REFERENCES workout_template_versions(id) ON DELETE CASCADE,
                position INTEGER NOT NULL CHECK (position >= 0),
                exercise_id TEXT NOT NULL REFERENCES exercises(id),
                target_sets INTEGER NOT NULL CHECK (target_sets > 0),
                rep_min INTEGER NOT NULL CHECK (rep_min > 0),
                rep_max INTEGER NOT NULL CHECK (rep_max >= rep_min),
                rest_seconds INTEGER NOT NULL CHECK (rest_seconds >= 0),
                PRIMARY KEY (workout_template_version_id, position)
            ) STRICT"#,
            r#"CREATE TABLE workout_sessions (
                id TEXT PRIMARY KEY CHECK (length(id) = 36),
                workout_template_version_id TEXT NOT NULL REFERENCES workout_template_versions(id),
                started_at_ms INTEGER NOT NULL CHECK (started_at_ms > 0),
                note TEXT NOT NULL DEFAULT ''
            ) STRICT"#,
            r#"CREATE TABLE workout_session_completions (
                workout_session_id TEXT PRIMARY KEY REFERENCES workout_sessions(id) ON DELETE CASCADE,
                completed_at_ms INTEGER NOT NULL CHECK (completed_at_ms > 0)
            ) STRICT"#,
            r#"CREATE TABLE workout_sets (
                id TEXT PRIMARY KEY CHECK (length(id) = 36),
                workout_session_id TEXT NOT NULL REFERENCES workout_sessions(id) ON DELETE CASCADE,
                exercise_id TEXT NOT NULL REFERENCES exercises(id),
                set_number INTEGER NOT NULL CHECK (set_number > 0),
                load_grams INTEGER NOT NULL CHECK (load_grams >= 0),
                reps INTEGER NOT NULL CHECK (reps >= 0),
                completed_at_ms INTEGER NOT NULL CHECK (completed_at_ms > 0),
                UNIQUE (workout_session_id, exercise_id, set_number)
            ) STRICT"#,
            r#"CREATE INDEX workout_sessions_started_at_idx ON workout_sessions(started_at_ms)"#,
            r#"CREATE INDEX workout_sets_session_idx
                ON workout_sets(workout_session_id, exercise_id, set_number)"#,
        ],
    },
    Migration {
        version: 4,
        name: "weight",
        statements: &[
            r#"CREATE TABLE weight_measurements (
                id TEXT PRIMARY KEY CHECK (length(id) = 36),
                measured_at_ms INTEGER NOT NULL CHECK (measured_at_ms > 0),
                weight_grams INTEGER NOT NULL CHECK (weight_grams > 0),
                note TEXT NOT NULL DEFAULT '',
                created_at_ms INTEGER NOT NULL CHECK (created_at_ms > 0)
            ) STRICT"#,
            r#"CREATE INDEX weight_measurements_measured_at_idx
                ON weight_measurements(measured_at_ms)"#,
        ],
    },
    Migration {
        version: 5,
        name: "preserve_open_food_facts_source",
        statements: &[r#"ALTER TABLE open_food_facts_products
            ADD COLUMN source_json TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(source_json))"#],
    },
    Migration {
        version: 6,
        name: "progress_photos",
        statements: &[
            r#"CREATE TABLE progress_photos (
                id TEXT PRIMARY KEY CHECK (
                    length(id) = 36
                    AND substr(id, 9, 1) = '-'
                    AND substr(id, 14, 1) = '-'
                    AND substr(id, 19, 1) = '-'
                    AND substr(id, 24, 1) = '-'
                    AND replace(id, '-', '') NOT GLOB '*[^0-9a-f]*'
                ),
                captured_at_ms INTEGER NOT NULL CHECK (captured_at_ms > 0),
                uploaded_at_ms INTEGER NOT NULL CHECK (uploaded_at_ms > 0),
                width_px INTEGER NOT NULL CHECK (width_px BETWEEN 1 AND 2048),
                height_px INTEGER NOT NULL CHECK (height_px BETWEEN 1 AND 2048),
                mime_type TEXT NOT NULL CHECK (mime_type = 'image/jpeg'),
                byte_length INTEGER NOT NULL CHECK (byte_length BETWEEN 100 AND 1500000),
                image_data BLOB NOT NULL CHECK (length(image_data) = byte_length)
            ) STRICT"#,
            r#"CREATE INDEX progress_photos_captured_at_idx
                ON progress_photos(captured_at_ms DESC)"#,
        ],
    },
    Migration {
        version: 7,
        name: "dumbbell_program_and_weight_goal",
        statements: &[
            r#"CREATE TABLE body_weight_goals (
                singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
                direction TEXT NOT NULL CHECK (direction IN ('lose', 'maintain', 'gain')),
                weekly_change_grams_min INTEGER NOT NULL CHECK (weekly_change_grams_min >= 0),
                weekly_change_grams_max INTEGER NOT NULL
                    CHECK (weekly_change_grams_max >= weekly_change_grams_min),
                updated_at_ms INTEGER NOT NULL CHECK (updated_at_ms > 0)
            ) STRICT"#,
            r#"INSERT INTO exercises (id, name, instructions, active, created_at_ms) VALUES
                ('10000000-0000-4000-8000-000000000001', 'Goblet squat', '', 1, 1788480000000),
                ('10000000-0000-4000-8000-000000000002', 'Flat dumbbell bench press', '', 1, 1788480000000),
                ('10000000-0000-4000-8000-000000000003', 'One-arm dumbbell row', '', 1, 1788480000000),
                ('10000000-0000-4000-8000-000000000004', 'Dumbbell Romanian deadlift', '', 1, 1788480000000),
                ('10000000-0000-4000-8000-000000000005', 'Reverse crunch', '', 1, 1788480000000),
                ('10000000-0000-4000-8000-000000000006', 'Bulgarian split squat', '', 1, 1788480000000),
                ('10000000-0000-4000-8000-000000000007', 'Incline dumbbell bench press', '', 1, 1788480000000),
                ('10000000-0000-4000-8000-000000000008', 'Chest-supported dumbbell row', '', 1, 1788480000000),
                ('10000000-0000-4000-8000-000000000009', 'Seated dumbbell overhead press', '', 1, 1788480000000),
                ('10000000-0000-4000-8000-000000000010', 'Plank', '', 1, 1788480000000)"#,
            r#"INSERT INTO workout_templates (id, name, active, created_at_ms) VALUES
                ('20000000-0000-4000-8000-000000000001', 'Dumbbell A', 1, 1788480000000),
                ('20000000-0000-4000-8000-000000000002', 'Dumbbell B', 1, 1788480000000)"#,
            r#"INSERT INTO workout_template_versions
                (id, workout_template_id, version, created_at_ms) VALUES
                ('30000000-0000-4000-8000-000000000001', '20000000-0000-4000-8000-000000000001', 1, 1788480000000),
                ('30000000-0000-4000-8000-000000000002', '20000000-0000-4000-8000-000000000002', 1, 1788480000000)"#,
            r#"INSERT INTO workout_template_exercises
                (workout_template_version_id, position, exercise_id, target_sets, rep_min, rep_max, rest_seconds) VALUES
                ('30000000-0000-4000-8000-000000000001', 0, '10000000-0000-4000-8000-000000000001', 3, 8, 12, 120),
                ('30000000-0000-4000-8000-000000000001', 1, '10000000-0000-4000-8000-000000000002', 3, 8, 12, 120),
                ('30000000-0000-4000-8000-000000000001', 2, '10000000-0000-4000-8000-000000000003', 3, 8, 12, 120),
                ('30000000-0000-4000-8000-000000000001', 3, '10000000-0000-4000-8000-000000000004', 3, 8, 12, 120),
                ('30000000-0000-4000-8000-000000000001', 4, '10000000-0000-4000-8000-000000000005', 3, 10, 20, 60),
                ('30000000-0000-4000-8000-000000000002', 0, '10000000-0000-4000-8000-000000000006', 3, 8, 12, 120),
                ('30000000-0000-4000-8000-000000000002', 1, '10000000-0000-4000-8000-000000000007', 3, 8, 12, 120),
                ('30000000-0000-4000-8000-000000000002', 2, '10000000-0000-4000-8000-000000000008', 3, 8, 12, 120),
                ('30000000-0000-4000-8000-000000000002', 3, '10000000-0000-4000-8000-000000000009', 3, 8, 12, 120),
                ('30000000-0000-4000-8000-000000000002', 4, '10000000-0000-4000-8000-000000000010', 3, 30, 60, 60)"#,
            r#"CREATE UNIQUE INDEX workout_sessions_template_day_idx
                ON workout_sessions(workout_template_version_id, started_at_ms)"#,
        ],
    },
    Migration {
        version: 8,
        name: "waist_review",
        statements: &[r#"CREATE TABLE waist_measurements (
            id TEXT PRIMARY KEY CHECK (length(id) = 36),
            measured_at_ms INTEGER NOT NULL CHECK (measured_at_ms > 0),
            millimeters INTEGER NOT NULL CHECK (millimeters BETWEEN 300 AND 2500)
        ) STRICT"#],
    },
    Migration {
        version: 9,
        name: "short_upper_lower_split",
        statements: &[
            "UPDATE workout_templates SET active = 0 WHERE id IN ('20000000-0000-4000-8000-000000000001', '20000000-0000-4000-8000-000000000002')",
            r#"INSERT INTO workout_templates (id, name, active, created_at_ms) VALUES ('20000000-0000-4000-8000-000000000003', 'Upper A', 1, 1788825600000),
('20000000-0000-4000-8000-000000000004', 'Lower A + core', 1, 1788825600000),
('20000000-0000-4000-8000-000000000005', 'Upper B', 1, 1788825600000),
('20000000-0000-4000-8000-000000000006', 'Lower B + core', 1, 1788825600000)"#,
            r#"INSERT INTO workout_template_versions (id, workout_template_id, version, created_at_ms) VALUES ('30000000-0000-4000-8000-000000000003', '20000000-0000-4000-8000-000000000003', 1, 1788825600000),
('30000000-0000-4000-8000-000000000004', '20000000-0000-4000-8000-000000000004', 1, 1788825600000),
('30000000-0000-4000-8000-000000000005', '20000000-0000-4000-8000-000000000005', 1, 1788825600000),
('30000000-0000-4000-8000-000000000006', '20000000-0000-4000-8000-000000000006', 1, 1788825600000)"#,
            r#"INSERT INTO workout_template_exercises (workout_template_version_id, position, exercise_id, target_sets, rep_min, rep_max, rest_seconds) VALUES ('30000000-0000-4000-8000-000000000003', 0, '10000000-0000-4000-8000-000000000002', 3, 8, 12, 120),
('30000000-0000-4000-8000-000000000003', 1, '10000000-0000-4000-8000-000000000003', 3, 8, 12, 120),
('30000000-0000-4000-8000-000000000004', 0, '10000000-0000-4000-8000-000000000001', 3, 8, 12, 120),
('30000000-0000-4000-8000-000000000004', 1, '10000000-0000-4000-8000-000000000004', 3, 8, 12, 120),
('30000000-0000-4000-8000-000000000004', 2, '10000000-0000-4000-8000-000000000005', 3, 10, 20, 60),
('30000000-0000-4000-8000-000000000005', 0, '10000000-0000-4000-8000-000000000007', 3, 8, 12, 120),
('30000000-0000-4000-8000-000000000005', 1, '10000000-0000-4000-8000-000000000008', 3, 8, 12, 120),
('30000000-0000-4000-8000-000000000005', 2, '10000000-0000-4000-8000-000000000009', 3, 8, 12, 120),
('30000000-0000-4000-8000-000000000006', 0, '10000000-0000-4000-8000-000000000006', 3, 8, 12, 120),
('30000000-0000-4000-8000-000000000006', 1, '10000000-0000-4000-8000-000000000010', 3, 30, 60, 60)"#,
        ],
    },
    Migration {
        version: 10,
        name: "workout_progression",
        statements: &[
            "ALTER TABLE workout_sets ADD COLUMN target_load_grams INTEGER NOT NULL DEFAULT 0 CHECK (target_load_grams >= 0)",
            "ALTER TABLE workout_sets ADD COLUMN target_reps INTEGER NOT NULL DEFAULT 0 CHECK (target_reps >= 0)",
            "ALTER TABLE workout_sets ADD COLUMN ready INTEGER NOT NULL DEFAULT 0 CHECK (ready IN (0, 1))",
        ],
    },
    Migration {
        version: 11,
        name: "upper_b_supported_one_arm_row",
        statements: &[
            r#"INSERT INTO workout_template_versions
                (id, workout_template_id, version, created_at_ms)
                VALUES ('30000000-0000-4000-8000-000000000007', '20000000-0000-4000-8000-000000000005', 2, 1789603200000)"#,
            r#"INSERT INTO workout_template_exercises
                (workout_template_version_id, position, exercise_id, target_sets, rep_min, rep_max, rest_seconds)
                SELECT '30000000-0000-4000-8000-000000000007', position,
                    CASE WHEN exercise_id = '10000000-0000-4000-8000-000000000008'
                        THEN '10000000-0000-4000-8000-000000000003' ELSE exercise_id END,
                    target_sets, rep_min, rep_max, rest_seconds
                FROM workout_template_exercises
                WHERE workout_template_version_id = '30000000-0000-4000-8000-000000000005'"#,
        ],
    },
    Migration {
        version: 12,
        name: "food_ingredient_snapshots",
        statements: &[
            "ALTER TABLE food_log_entries ADD COLUMN ingredients_json TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(ingredients_json) AND json_type(ingredients_json) = 'array')",
        ],
    },
    Migration {
        version: 13,
        name: "reserved_13",
        statements: &[],
    },
    Migration {
        version: 14,
        name: "reserved_14",
        statements: &[],
    },
];

const CREATE_MIGRATIONS_TABLE: &str = r#"CREATE TABLE IF NOT EXISTS _schema_migrations (
    version INTEGER PRIMARY KEY CHECK (version > 0),
    name TEXT NOT NULL UNIQUE CHECK (length(name) > 0),
    applied_at_ms INTEGER NOT NULL CHECK (applied_at_ms > 0)
) STRICT"#;

pub fn migrate(state: &State) -> worker::Result<()> {
    let sql = state.storage().sql();
    sql.exec("PRAGMA foreign_keys = ON", None)?;
    sql.exec(CREATE_MIGRATIONS_TABLE, None)?;

    let applied = sql
        .exec("SELECT version FROM _schema_migrations", None)?
        .to_array::<AppliedMigration>()?
        .into_iter()
        .map(|migration| migration.version)
        .collect::<HashSet<_>>();

    for migration in MIGRATIONS {
        if applied.contains(&migration.version) {
            continue;
        }
        for statement in migration.statements {
            sql.exec(statement, None)?;
        }
        sql.exec(
            "INSERT INTO _schema_migrations (version, name, applied_at_ms) VALUES (?, ?, ?)",
            Some(vec![
                SqlStorageValue::Integer(i64::from(migration.version)),
                SqlStorageValue::String(migration.name.to_string()),
                SqlStorageValue::Integer(Date::now().as_millis() as i64),
            ]),
        )?;
    }

    let now_ms = Date::now().as_millis() as i64;
    sql.exec(
        "INSERT OR IGNORE INTO app_settings
            (singleton, timezone, weight_unit, created_at_ms, updated_at_ms)
            VALUES (1, 'UTC', 'kg', ?, ?)",
        Some(vec![
            SqlStorageValue::Integer(now_ms),
            SqlStorageValue::Integer(now_ms),
        ]),
    )?;
    sql.exec(
        "UPDATE app_settings SET created_at_ms = ?, updated_at_ms = ?
            WHERE singleton = 1 AND created_at_ms = 1 AND updated_at_ms = 1",
        Some(vec![
            SqlStorageValue::Integer(now_ms),
            SqlStorageValue::Integer(now_ms),
        ]),
    )?;

    sql.exec("PRAGMA optimize", None)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_domain_tables_are_strict() {
        for migration in MIGRATIONS {
            for statement in migration.statements {
                if statement.starts_with("CREATE TABLE") {
                    assert!(statement.trim_end().ends_with("STRICT"));
                }
            }
        }
    }

    #[test]
    fn migrations_are_ordered_and_unique() {
        let versions = MIGRATIONS
            .iter()
            .map(|migration| migration.version)
            .collect::<Vec<_>>();
        assert_eq!(
            versions,
            vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14]
        );
    }
}
