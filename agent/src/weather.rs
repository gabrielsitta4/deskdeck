use crate::config::Place;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Clone, PartialEq, Debug)]
pub struct Weather {
    pub city: String,
    pub temperature: i32,
    pub code: u8,
    pub is_day: bool,
    pub high: i32,
    pub low: i32,
}

#[derive(Deserialize)]
struct Forecast {
    current: Current,
    daily: Daily,
}

#[derive(Deserialize)]
struct Current {
    temperature_2m: f64,
    weather_code: u8,
    is_day: u8,
}

#[derive(Deserialize)]
struct Daily {
    temperature_2m_max: Vec<f64>,
    temperature_2m_min: Vec<f64>,
}

pub async fn fetch(client: &reqwest::Client, place: &Place) -> Result<Weather, reqwest::Error> {
    let forecast: Forecast = client
        .get("https://api.open-meteo.com/v1/forecast")
        .query(&[
            ("latitude", place.lat.to_string()),
            ("longitude", place.lon.to_string()),
            ("current", "temperature_2m,weather_code,is_day".to_owned()),
            ("daily", "temperature_2m_max,temperature_2m_min".to_owned()),
            ("timezone", "auto".to_owned()),
            ("forecast_days", "1".to_owned()),
        ])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(Weather {
        city: place.city.clone(),
        temperature: forecast.current.temperature_2m.round() as i32,
        code: forecast.current.weather_code,
        is_day: forecast.current.is_day == 1,
        high: forecast.daily.temperature_2m_max.first().copied().unwrap_or_default().round() as i32,
        low: forecast.daily.temperature_2m_min.first().copied().unwrap_or_default().round() as i32,
    })
}
