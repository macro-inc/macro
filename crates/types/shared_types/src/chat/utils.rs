#[derive(serde::Serialize, serde::Deserialize, Debug)]
#[cfg_attr(feature = "sqlx", derive(sqlx::FromRow))]
#[serde(rename_all = "snake_case")]
pub struct NumericID {
    pub id: i64,
}
