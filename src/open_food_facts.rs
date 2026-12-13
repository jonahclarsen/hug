use serde::{Deserialize, Deserializer, Serialize, de::Error as _};
use url::Url;
use worker::{Fetch, Headers, Method, Request, RequestInit};

const PRODUCT_FIELDS: &str = "code,product_name,generic_name,brands,quantity,serving_size,ingredients_text,ingredients_lc,ingredients,nutriments,categories_tags,labels_tags,allergens_tags,image_front_small_url,last_modified_t,schema_version,nutrition_data_per";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GetProductInput {
    pub code: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchProductsInput {
    pub category: String,
    pub page: u32,
    pub page_size: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GetProductOutput {
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub status_verbose: String,
    #[serde(default)]
    pub product: Option<Product>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SearchProductsOutput {
    #[serde(default)]
    pub count: u64,
    #[serde(default)]
    pub page: u32,
    #[serde(default)]
    pub page_size: u32,
    #[serde(default)]
    pub page_count: u32,
    #[serde(default)]
    pub products: Vec<Product>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Product {
    #[serde(default)]
    pub code: String,
    #[serde(default)]
    pub product_name: String,
    #[serde(default)]
    pub generic_name: String,
    #[serde(default)]
    pub brands: String,
    #[serde(default)]
    pub quantity: String,
    #[serde(default)]
    pub serving_size: String,
    #[serde(default)]
    pub ingredients_text: String,
    #[serde(default)]
    pub ingredients_lc: String,
    #[serde(default)]
    pub ingredients: Vec<Ingredient>,
    #[serde(default)]
    pub nutriments: Nutriments,
    #[serde(default)]
    pub categories_tags: Vec<String>,
    #[serde(default)]
    pub labels_tags: Vec<String>,
    #[serde(default)]
    pub allergens_tags: Vec<String>,
    #[serde(default)]
    pub image_front_small_url: String,
    #[serde(default)]
    pub last_modified_t: i64,
    #[serde(default)]
    pub schema_version: i64,
    #[serde(default)]
    pub nutrition_data_per: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Ingredient {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub text: String,
    #[serde(default, deserialize_with = "deserialize_optional_f64")]
    pub percent_estimate: Option<f64>,
    #[serde(default)]
    pub vegan: Option<String>,
    #[serde(default)]
    pub vegetarian: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Nutriments {
    #[serde(
        default,
        rename = "energy-kcal_100g",
        deserialize_with = "deserialize_optional_f64"
    )]
    pub energy_kcal_100g: Option<f64>,
    #[serde(
        default,
        rename = "energy-kcal_serving",
        deserialize_with = "deserialize_optional_f64"
    )]
    pub energy_kcal_serving: Option<f64>,
    #[serde(
        default,
        rename = "proteins_100g",
        deserialize_with = "deserialize_optional_f64"
    )]
    pub proteins_100g: Option<f64>,
    #[serde(
        default,
        rename = "proteins_serving",
        deserialize_with = "deserialize_optional_f64"
    )]
    pub proteins_serving: Option<f64>,
    #[serde(
        default,
        rename = "carbohydrates_100g",
        deserialize_with = "deserialize_optional_f64"
    )]
    pub carbohydrates_100g: Option<f64>,
    #[serde(
        default,
        rename = "carbohydrates_serving",
        deserialize_with = "deserialize_optional_f64"
    )]
    pub carbohydrates_serving: Option<f64>,
    #[serde(
        default,
        rename = "fat_100g",
        deserialize_with = "deserialize_optional_f64"
    )]
    pub fat_100g: Option<f64>,
    #[serde(
        default,
        rename = "fat_serving",
        deserialize_with = "deserialize_optional_f64"
    )]
    pub fat_serving: Option<f64>,
    #[serde(
        default,
        rename = "sugars_100g",
        deserialize_with = "deserialize_optional_f64"
    )]
    pub sugars_100g: Option<f64>,
    #[serde(
        default,
        rename = "fiber_100g",
        deserialize_with = "deserialize_optional_f64"
    )]
    pub fiber_100g: Option<f64>,
    #[serde(
        default,
        rename = "salt_100g",
        deserialize_with = "deserialize_optional_f64"
    )]
    pub salt_100g: Option<f64>,
}

fn deserialize_optional_f64<'de, D>(deserializer: D) -> Result<Option<f64>, D::Error>
where
    D: Deserializer<'de>,
{
    match Option::<serde_json::Value>::deserialize(deserializer)? {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::Number(value)) => value
            .as_f64()
            .ok_or_else(|| D::Error::custom("number is outside f64 range"))
            .map(Some),
        Some(serde_json::Value::String(value)) if value.trim().is_empty() => Ok(None),
        Some(serde_json::Value::String(value)) => {
            value.parse::<f64>().map(Some).map_err(D::Error::custom)
        }
        Some(_) => Err(D::Error::custom(
            "expected a number, numeric string, or null",
        )),
    }
}

#[derive(Debug, Clone)]
pub struct OpenFoodFactsClient {
    base_url: Url,
    user_agent: String,
}

impl OpenFoodFactsClient {
    pub fn production() -> worker::Result<Self> {
        Ok(Self {
            base_url: Url::parse("https://world.openfoodfacts.org/")?,
            user_agent: "FoodAndWeights/0.1".to_string(),
        })
    }

    pub async fn get_product(&self, input: &GetProductInput) -> worker::Result<GetProductOutput> {
        validate_barcode(&input.code)?;
        let mut url = self
            .base_url
            .join(&format!("api/v3/product/{}", input.code))?;
        url.query_pairs_mut().append_pair("fields", PRODUCT_FIELDS);
        self.get_json(url).await
    }

    pub async fn search_products(
        &self,
        input: &SearchProductsInput,
    ) -> worker::Result<SearchProductsOutput> {
        if input.category.trim().is_empty() {
            return Err(worker::Error::RustError(
                "Open Food Facts category cannot be empty".into(),
            ));
        }
        if !(1..=24).contains(&input.page_size) {
            return Err(worker::Error::RustError(
                "Open Food Facts page_size must be between 1 and 24".into(),
            ));
        }

        let mut url = self.base_url.join("api/v2/search")?;
        url.query_pairs_mut()
            .append_pair("categories_tags_en", input.category.trim())
            .append_pair("page", &input.page.max(1).to_string())
            .append_pair("page_size", &input.page_size.to_string())
            .append_pair("fields", PRODUCT_FIELDS);
        self.get_json(url).await
    }

    async fn get_json<T>(&self, url: Url) -> worker::Result<T>
    where
        T: for<'de> Deserialize<'de>,
    {
        let headers = Headers::new();
        headers.set("Accept", "application/json")?;
        headers.set("User-Agent", &self.user_agent)?;
        // Fetch runtimes may replace User-Agent; Open Food Facts explicitly accepts this alias.
        headers.set("X-User-Agent", &self.user_agent)?;

        let mut init = RequestInit::new();
        init.with_method(Method::Get).with_headers(headers);
        let request = Request::new_with_init(url.as_str(), &init)?;
        let mut response = Fetch::Request(request).send().await?;
        let status = response.status_code();
        let body = response.text().await?;
        if !(200..300).contains(&status) {
            let details = body.chars().take(200).collect::<String>();
            return Err(worker::Error::RustError(format!(
                "Open Food Facts returned HTTP {status}: {}",
                details.trim()
            )));
        }
        serde_json::from_str::<T>(&body).map_err(|error| {
            worker::Error::RustError(format!("invalid Open Food Facts response: {error}"))
        })
    }
}

fn validate_barcode(code: &str) -> worker::Result<()> {
    if !(4..=40).contains(&code.len()) || !code.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(worker::Error::RustError(
            "Open Food Facts barcode must contain 4 to 40 digits".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_the_sparse_product_shape() {
        let response: GetProductOutput = serde_json::from_str(
            r#"{"status":"success","product":{"code":"3017620422003","product_name":"Nutella","nutriments":{"energy-kcal_100g":539,"proteins_100g":6.3}}}"#,
        )
        .unwrap();
        let product = response.product.unwrap();
        assert_eq!(product.product_name, "Nutella");
        assert_eq!(product.nutriments.energy_kcal_100g, Some(539.0));
        assert!(product.ingredients.is_empty());
    }

    #[test]
    fn rejects_non_numeric_barcodes() {
        assert!(validate_barcode("not-a-barcode").is_err());
    }

    #[test]
    fn accepts_numeric_strings_from_sparse_search_results() {
        let ingredient: Ingredient =
            serde_json::from_str(r#"{"id":"en:milk","percent_estimate":"66.5"}"#).unwrap();
        assert_eq!(ingredient.percent_estimate, Some(66.5));
    }
}
