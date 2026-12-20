mod state;
mod nested;
mod missing;

#[cfg(windows)]
mod windows;

#[path = "odd/place.rs"]
mod placed;

#[cfg(test)]
mod tests;

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub struct Record {
    pub name: String,
}
