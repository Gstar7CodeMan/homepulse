//! News provider aggregating Hacker News (Algolia) and Spaceflight News API v4.

use std::time::Duration;

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::providers::{url_encode, AppState};

/// Query parameters for `GET /api/v1/news`.
#[derive(Debug, Deserialize, Default)]
pub struct NewsQuery {
    pub source: Option<String>,
    pub topic: Option<String>,
    pub limit: Option<usize>,
}

/// Normalized news feed response.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewsResponse {
    pub provider: String,
    pub topic: String,
    pub count: usize,
    pub articles: Vec<NewsArticle>,
    pub cached: bool,
    pub fetched_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewsArticle {
    pub title: String,
    pub url: String,
    pub source: String,
    pub author: Option<String>,
    pub published_at: Option<String>,
    pub score: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct HnSearchResponse {
    hits: Vec<HnHit>,
}

#[derive(Debug, Deserialize)]
struct HnHit {
    #[serde(rename = "objectID")]
    object_id: String,
    title: Option<String>,
    url: Option<String>,
    author: Option<String>,
    created_at: Option<String>,
    points: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct SpaceflightResponse {
    results: Vec<SpaceflightArticle>,
}

#[derive(Debug, Deserialize)]
struct SpaceflightArticle {
    title: String,
    url: String,
    news_site: String,
    published_at: String,
}

/// Fetches latest news headlines from `hn` (default) or `spaceflight`.
pub async fn get_news(state: &AppState, query: &NewsQuery) -> Result<NewsResponse, AppError> {
    let source = query
        .source
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("hn")
        .to_ascii_lowercase();

    if source != "hn" && source != "spaceflight" {
        return Err(AppError::BadRequest(
            "'source' must be either 'hn' or 'spaceflight'".into(),
        ));
    }

    let limit = query.limit.unwrap_or(10);
    if !(1..=25).contains(&limit) {
        return Err(AppError::BadRequest(
            "'limit' must be between 1 and 25".into(),
        ));
    }

    let topic = query
        .topic
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&state.config.defaults.news_topic)
        .to_string();

    if topic.len() > 80 {
        return Err(AppError::BadRequest(
            "'topic' must be 80 characters or fewer".into(),
        ));
    }

    let cache_key = format!("news:{source}:{}:{limit}", topic.to_ascii_lowercase());
    let ttl = Duration::from_secs(state.config.resilience.cache_ttl_news_secs);
    let provider_name = if source == "hn" {
        "news_hn"
    } else {
        "news_spaceflight"
    };

    let result = state
        .cached_or_fetch(provider_name, cache_key, ttl, || async {
            let articles = if source == "hn" {
                let url = format!(
                    "{}/api/v1/search?query={}&tags=story&hitsPerPage={limit}",
                    state.config.upstreams.hn_base_url,
                    url_encode(&topic)
                );
                let raw: HnSearchResponse = state.fetch_json(provider_name, &url).await?;
                raw.hits
                    .into_iter()
                    .filter_map(|hit| {
                        let title = hit.title?;
                        let url = hit.url.unwrap_or_else(|| {
                            format!("https://news.ycombinator.com/item?id={}", hit.object_id)
                        });
                        Some(NewsArticle {
                            title,
                            url,
                            source: "Hacker News".into(),
                            author: hit.author,
                            published_at: hit.created_at,
                            score: hit.points,
                        })
                    })
                    .collect::<Vec<_>>()
            } else {
                let url = format!(
                    "{}/v4/articles/?limit={limit}&search={}",
                    state.config.upstreams.spaceflight_base_url,
                    url_encode(&topic)
                );
                let raw: SpaceflightResponse = state.fetch_json(provider_name, &url).await?;
                raw.results
                    .into_iter()
                    .map(|item| NewsArticle {
                        title: item.title,
                        url: item.url,
                        source: item.news_site,
                        author: None,
                        published_at: Some(item.published_at),
                        score: None,
                    })
                    .collect::<Vec<_>>()
            };

            let count = articles.len();
            Ok(NewsResponse {
                provider: source.clone(),
                topic: topic.clone(),
                count,
                articles,
                cached: false,
                fetched_at: Utc::now().to_rfc3339(),
            })
        })
        .await?;

    let mut response = result.data;
    response.cached = result.cached;
    Ok(response)
}
