use std::collections::HashMap;
use futures::{stream::Stream};
use futures_util::FutureExt;
use std::pin::Pin;

use serde::{Deserialize, Serialize};

use crate::error::PinError;
use crate::{
    client::{Response},
};

#[derive(Clone, Debug, Default)]
pub struct AppInfo {
    pub name: String,
    pub url: Option<String>,
    pub version: Option<String>,
}

impl ToString for AppInfo {
    fn to_string(&self) -> String {
        match (&self.version, &self.url) {
            (Some(a), Some(b)) => format!("{}/{} ({})", &self.name, a, b),
            (Some(a), None) => format!("{}/{}", &self.name, a),
            (None, Some(b)) => format!("{} ({})", &self.name, b),
            _ => self.name.to_string(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Headers {
    pub user_agent: String,
}

impl Headers {
    pub fn to_array(&self) -> [(&str, Option<&str>); 1] {
        [
            ("User-Agent", Some(&self.user_agent)),
        ]
    }
}

#[derive(Debug, serde::Deserialize)]
pub struct Single<T> {
    pub response: T
}

pub type Paginator<'a, T> = Pin<Box<dyn Stream<Item = T> + 'a + Send>>;

pub fn paginate<'a, T, Request>(req: Request, per_page: u32) -> Paginator<'a, Result<T, PinError>>
where
    T: 'a + Unpin + Send,
    Request: 'a + Fn(u32, u32) -> Response<Page<T>> + Send,
{
    use async_stream::stream;
    // Pin Payments pages are 1-indexed.
    let mut page_n = 1;
    Box::pin(stream! {
        loop {
            let request = req(page_n, per_page);
            let page = request.await?;
            let has_more = page.pagination.has_more() && !page.items.is_empty();
            for item in page.items {
                yield Ok(item);
            }
            if !has_more {
                break;
            }
            page_n += 1
        }
    })
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PaginationDetails {
    pub current: u64,
    pub previous: Option<u64>,
    pub next: Option<u64>,
    pub per_page: u32,
    pub pages: Option<u32>,
    pub count: u64
}

impl PaginationDetails {
    /// Whether there are further pages after this one.
    ///
    /// Most endpoints return the full pagination object (`next`, `previous`, `pages`), but some
    /// (e.g. plans and subscriptions) only return `current`, `per_page` and `count`. In that case
    /// the presence of further pages is derived from the total count.
    pub fn has_more(&self) -> bool {
        if self.next.is_some() {
            return true;
        }
        if self.pages.is_some() {
            return false;
        }
        self.current.saturating_mul(self.per_page as u64) < self.count
    }
}

/// A single page of a paginated list of objects.
#[derive(Debug, Deserialize, Serialize)]
pub struct Page<T> {
    #[serde(rename = "response")]
    pub items: Vec<T>,
    pub pagination: PaginationDetails
}

pub type Metadata = HashMap<String, String>;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub struct RangeBounds<T> {
    pub gt: Option<T>,
    pub gte: Option<T>,
    pub lt: Option<T>,
    pub lte: Option<T>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortDirection {
    Asc = 1,
    Desc = -1
}

impl Serialize for SortDirection {
    /// The API expects `1` for ascending and `-1` for descending.
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_i8(*self as i8)
    }
}

/// Serializes an optional date in the `YYYY/MM/DD` format expected by the search endpoints.
pub mod search_date {
    use serde::Serializer;
    use time::{Date, macros::format_description};

    pub fn serialize<S: Serializer>(date: &Option<Date>, serializer: S) -> Result<S::Ok, S::Error> {
        match date {
            Some(d) => {
                let formatted = d
                    .format(format_description!("[year]/[month]/[day]"))
                    .map_err(serde::ser::Error::custom)?;
                serializer.serialize_str(&formatted)
            }
            None => serializer.serialize_none(),
        }
    }
}

impl<T> Default for RangeBounds<T> {
    fn default() -> Self {
        RangeBounds { gt: None, gte: None, lt: None, lte: None }
    }
}

pub fn to_snakecase(camel: &str) -> String {
    let mut i = 0;
    let mut snake = String::new();
    let mut chars = camel.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch.is_uppercase() {
            if i > 0 && !chars.peek().unwrap_or(&'A').is_uppercase() {
                snake.push('_');
            }
            snake.push(ch.to_lowercase().next().unwrap_or(ch));
        } else {
            snake.push(ch);
        }
        i += 1;
    }

    snake
}

pub fn unpack_contained<T: 'static>(container_response: Response<Single<T>>) -> Response<T> {
    Box::pin(container_response.map(|pb| pb.map(|single| single.response)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pagination(current: u64, next: Option<u64>, pages: Option<u32>, per_page: u32, count: u64) -> PaginationDetails {
        PaginationDetails { current, previous: None, next, per_page, pages, count }
    }

    #[test]
    fn has_more_with_full_pagination() {
        assert!(pagination(1, Some(2), Some(2), 25, 30).has_more());
        assert!(!pagination(2, None, Some(2), 25, 30).has_more());
    }

    #[test]
    fn has_more_with_count_only_pagination() {
        // e.g. /plans and /subscriptions, which omit next/previous/pages
        assert!(pagination(1, None, None, 25, 30).has_more());
        assert!(!pagination(2, None, None, 25, 30).has_more());
        assert!(!pagination(1, None, None, 25, 25).has_more());
        assert!(!pagination(1, None, None, 25, 0).has_more());
    }

    #[test]
    fn sort_direction_serializes_as_integer() {
        #[derive(Serialize)]
        struct Q { direction: SortDirection }
        assert_eq!(serde_qs::to_string(&Q { direction: SortDirection::Asc }).unwrap(), "direction=1");
        assert_eq!(serde_qs::to_string(&Q { direction: SortDirection::Desc }).unwrap(), "direction=-1");
    }

    #[test]
    fn search_date_serializes_as_slash_date() {
        #[derive(Serialize)]
        struct Q {
            #[serde(with = "search_date", skip_serializing_if = "Option::is_none")]
            start_date: Option<time::Date>,
        }
        let q = Q { start_date: Some(time::macros::date!(2012-12-25)) };
        assert_eq!(serde_qs::to_string(&q).unwrap(), "start_date=2012%2F12%2F25");
        assert_eq!(serde_qs::to_string(&Q { start_date: None }).unwrap(), "");
    }

    #[test]
    fn to_snakecase() {
        use super::to_snakecase;

        assert_eq!(to_snakecase("snake_case").as_str(), "snake_case");
        assert_eq!(to_snakecase("CamelCase").as_str(), "camel_case");
        assert_eq!(to_snakecase("XMLHttpRequest").as_str(), "xml_http_request");
        assert_eq!(to_snakecase("UPPER").as_str(), "upper");
        assert_eq!(to_snakecase("lower").as_str(), "lower");
    }
}
